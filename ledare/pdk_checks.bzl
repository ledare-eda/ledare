# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Rules and providers for a PDK's list of sign-off checks, simulation pools, and estimates.

A PDK declares its checks with `ledare_check`, the toolbox programs that answer
them with `ledare_check_tool`, the layout simulation pools those checks read
with `ledare_pool`, and its estimates with `ledare_estimate`, then passes them
to `ledare_pdk(checks = ..., pools = ..., estimates = ...)`.

Re-exported from `//ledare:pdk.bzl` so a PDK package needs one `load`.
"""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("//ledare/signoff:program.bzl", _PdkCheckProgramInfo = "PdkCheckProgramInfo")
load("//third_party/drc:defs.bzl", "DrcConfigInfo")
load("//tools/proto:binary_proto.bzl", "binary_proto_action")

visibility("public")

PdkCheckProgramInfo = _PdkCheckProgramInfo

# Characters that break a single-line field in tables, logs or arguments files.
_LINE_BREAKS = {
    "\n": "a line feed",
    "\013": "a line tabulation",
    "\014": "a form feed",
    "\r": "a carriage return",
    "\034": "a file separator",
    "\035": "a group separator",
    "\036": "a record separator",
    "\302\205": "a next line (U+0085)",
    "\342\200\250": "a line separator (U+2028)",
    "\342\200\251": "a paragraph separator (U+2029)",
}

# Character classes for valid check and pool opt-out keys (`[a-z][a-z0-9_]*`),
# which must work cleanly in `--test_filter` (comma-separated with leading `-`
# exclusions) and as Bazel output group names.
_KEY_FIRST_CHARS = "abcdefghijklmnopqrstuvwxyz"
_KEY_CHARS = "abcdefghijklmnopqrstuvwxyz0123456789_"

# Check keys owned by Ledare that `ledare_check`, `ledare_pool`, and
# `ledare_pdk` refuse.
INVARIANT_CHECKS = ("drops", "matching", "postlayout", "symmetry")

RESERVED_CHECK_KEYS = {
    "Layout.finish": "Ledare's drawing finish check (rules index key)",
    "default": "Bazel's default output group, which would build every report",
    "drops": "Ledare's invariant (matched drops)",
    "effective_inputs": "Ledare's extracted reason-free effective inputs output (effective_inputs.binpb)",
    "extraction": "Ledare's invariant (rules index key)",
    "fill_mirrored": "Ledare's built-in sign-off table row (mirrored fill)",
    "fill_removed": "Ledare's built-in sign-off table row (fill removed under metal)",
    "g13": "Ledare's built-in sign-off table row (relaxed metal line width)",
    "g13_enclosure": "Ledare's built-in sign-off table row (relaxed cut enclosure)",
    "g13_end_cap": "Ledare's built-in sign-off table row (relaxed gate end cap)",
    "g13_space": "Ledare's built-in sign-off table row (relaxed metal space)",
    "gaps_alike": "Ledare's built-in sign-off table row (equal gaps)",
    "gate_artifacts": "Ledare's output group",
    "guidelines": "Ledare's extracted package-deck guideline declines output (guidelines.binpb)",
    "inheritable_effective_inputs": "Ledare's extracted reason-free inheritable effective inputs output (inheritable_effective_inputs.binpb)",
    "layout": "Ledare's built-in sign-off table row (no-layout block)",
    "lvs": "Ledare's invariant (LVS)",
    "matching": "Ledare's invariant (geometric matching)",
    "matching_guidance": "Ledare's built-in sign-off table row (matching guidelines)",
    "pdk_names": "Ledare's lint aspect output group",
    "postlayout": "Ledare's invariant (post-layout spec)",
    "quantity_dimensions": "Ledare's lint aspect output group",
    "rows_diff": "Ledare's built-in sign-off table row (relaxed step gate end)",
    "rows_poly": "Ledare's built-in sign-off table row (relaxed poly-to-diffusion space)",
    "signoff": "Ledare's sign-off test name",
    "spec": "Ledare's spec check name",
    "symmetry": "Ledare's invariant (electrical symmetry)",
    "transient_figures": "Ledare's extracted transient figures output (transient_figures.binpb)",
    "ty": "Ledare's Python type check aspect output group",
}

# Check key prefixes and suffixes reserved because exceptions extraction writes
# open-ended estimate outputs into `<extract>/<pdk>/` alongside `<check>.binpb`.
RESERVED_CHECK_KEY_PREFIXES = {
    "estimates_": "Ledare's extracted estimate-reasons outputs (estimates_<reader>.binpb)",
}

RESERVED_CHECK_KEY_SUFFIXES = {
    "_estimates": "Ledare's extracted taken-estimates outputs (<kind>_estimates.binpb)",
}

CHECK_BASIS = ["rule", "guideline"]

CHECK_TOOL_SHAPES = ["drc", "signoff", "pool_check"]

ESTIMATE_FILLS = ["mismatch", "stress", "signoff"]

# The fields of an estimate's figures (`PdkEstimate.signoff`, a
# `ledare.HazardAnswers`, the estimates' format) that
# `check_estimates.filled` can fill from `fills = "signoff"` estimates: every
# field of `ledare.HazardAnswers` (`ledare/pdk/signoff.proto`) outside
# `check_estimates.DRAWN` whose message
# (directly or through a singular sub-message, such as `matching.sizes`) holds
# an `answer` or `figure` oneof. Held in exact sync with the proto descriptor
# by `//ledare/pdk:estimates_test`.
ESTIMATE_ANSWER_FIELDS = (
    "aging",
    "antenna",
    "butted_taps",
    "contact_coverage",
    "density_gradients",
    "device_sizes",
    "diode_bias",
    "electromigration",
    "guard_rings",
    "high_voltage_wells",
    "hot_carriers",
    "matching",
    "mos_capacitor_area",
    "narrow_poly",
    "poly_currents",
    "preferred_resistor_currents",
    "redundant_cuts",
    "resistor_currents",
    "routing_over_resistors",
    "self_heating",
    "source_tap_distance",
    "speed_critical_fanout",
    "stress_migration",
    "substrate_injection",
    "tap_contacts",
    "u_shaped_diffusion",
    "voltages",
    "well_bias",
)

POOL_KINDS = ["electromigration"]

# The readings that the pools' readings program writes (`//ledare/toolbox/signoff:pool_readings`),
# and the Starlark traits that build orchestration and sweeps read of each:
# - `plans`: whether this check plans the electromigration pool itself
#   (`electromigration` alone);
# - `cells`: whether this check reads the layout's drawn cells (and therefore
#   does not run in circuit-only mode);
# - `hot_carriers`: whether this check's readings file is `HotCarriersReadings`
#   (`hot_carriers` alone).
# `POOL_READINGS` and `POOL_READINGS_POOLS` are derived directly from this table.
POOL_CHECK_SPECS = {
    "diode_bias": struct(plans = False, cells = False, hot_carriers = False),
    "electromigration": struct(plans = True, cells = True, hot_carriers = False),
    "high_voltage_wells": struct(plans = False, cells = True, hot_carriers = False),
    "hot_carriers": struct(plans = False, cells = False, hot_carriers = True),
    "narrow_poly": struct(plans = False, cells = True, hot_carriers = False),
    "poly_currents": struct(plans = False, cells = True, hot_carriers = False),
    "preferred_resistor_currents": struct(plans = False, cells = False, hot_carriers = False),
    "resistor_currents": struct(plans = False, cells = False, hot_carriers = False),
    "voltages": struct(plans = False, cells = False, hot_carriers = False),
}

# The sorted keys of `POOL_CHECK_SPECS`, one of which a `pool_check` tool states
# (`readings`).
POOL_READINGS = sorted(POOL_CHECK_SPECS.keys())

# The layout pools required by each readings kind: every pool reading reads the
# `electromigration` pool (which also carries MOSFET channel currents for
# `hot_carriers`).
POOL_READINGS_POOLS = {
    reading: ["electromigration"]
    for reading in POOL_CHECK_SPECS
}

SPEC_HELD_HOLDS = ["RESISTOR_SIZE", "SUPPLY_WIRING"]

SPEC_HELD_PURPOSES = [
    "manufacturing_yield",
    "matching_variation",
    "electrical_performance",
    "reliability",
    "rf_noise",
    "other_purpose",
]

_BASIS_PROTO = {
    "guideline": "CHECK_BASIS_GUIDELINE",
    "rule": "CHECK_BASIS_RULE",
}

_SHAPE_PROTO = {
    "drc": "CHECK_TOOL_SHAPE_DRC",
    "pool_check": "CHECK_TOOL_SHAPE_POOL_CHECK",
    "signoff": "CHECK_TOOL_SHAPE_SIGNOFF",
}

_ESTIMATE_FILLS_PROTO = {
    "mismatch": "ESTIMATE_FILLS_MISMATCH",
    "signoff": "ESTIMATE_FILLS_SIGNOFF",
    "stress": "ESTIMATE_FILLS_STRESS",
}

_POOL_KIND_PROTO = {
    "electromigration": "POOL_KIND_ELECTROMIGRATION",
}

_PURPOSE_PROTO = {
    "electrical_performance": "SPEC_HELD_PURPOSE_ELECTRICAL_PERFORMANCE",
    "manufacturing_yield": "SPEC_HELD_PURPOSE_MANUFACTURING_YIELD",
    "matching_variation": "SPEC_HELD_PURPOSE_MATCHING_VARIATION",
    "other_purpose": "SPEC_HELD_PURPOSE_OTHER",
    "reliability": "SPEC_HELD_PURPOSE_RELIABILITY",
    "rf_noise": "SPEC_HELD_PURPOSE_RF_NOISE",
}

PdkCheckConfigInfo = provider(
    doc = """The hazards that a check tool's configuration fills and the PDK
package estimates that filled it, returned by the toolbox's configuration
rules (and by `check_config` with empty `hazards` and `estimates` for a
plain file that fills no hazard) and read by `ledare_check_tool` so
`ledare_pdk` holds each tool's estimates equal to the PDK's.""",
    fields = {
        "estimates": "Sorted unique list of `PdkEstimateInfo` providers that filled this configuration.",
        "hazards": "Sorted unique list of `ledare.HazardAnswers` hazard names (`answers` values) that this configuration fills.",
    },
)

def _check_config_impl(ctx):
    if PdkCheckConfigInfo in ctx.attr.src:
        fail("%s: `check_config` wraps a plain file that fills no hazard, not %s which already provides `PdkCheckConfigInfo` (hazards %r); pass %s directly to `ledare_check_tool`" % (
            ctx.label,
            ctx.attr.src.label,
            ctx.attr.src[PdkCheckConfigInfo].hazards,
            ctx.attr.src.label,
        ))
    if ctx.attr.hazards:
        fail("%s: `check_config` wraps a configuration file that fills no hazard; `hazards` must be empty, got %r (use a toolbox configuration rule for a configuration that fills a hazard)" % (
            ctx.label,
            ctx.attr.hazards,
        ))
    src = ctx.file.src
    return [
        DefaultInfo(files = depset([src]), runfiles = ctx.runfiles(files = [src])),
        PdkCheckConfigInfo(
            estimates = [],
            hazards = [],
        ),
    ]

check_config = rule(
    implementation = _check_config_impl,
    doc = """Wraps a plain configuration file that fills no sign-off hazard, returning `PdkCheckConfigInfo(hazards = [], estimates = [])`.

Use `check_config` for a `signoff` or `pool_check` tool's `config` target that
no `ledare_estimate` fills (such as a compiled `ledare.HighVoltageWells` or
`ledare.DiodeBias` `.binpb`). Forwards `src` unchanged without adding an action.
""",
    attrs = {
        "hazards": attr.string_list(
            default = [],
            doc = "Hazards filled by this configuration; must be empty (`[]`).",
        ),
        "src": attr.label(
            allow_single_file = True,
            mandatory = True,
            doc = "Configuration file forwarded unchanged to `ledare_check_tool`.",
        ),
    },
)

PdkCheckToolInfo = provider(
    doc = "A configured sign-off check tool returned by `ledare_check_tool`.",
    fields = {
        "adapter": "DefaultInfo.files_to_run of the second-stage adapter executable (`shape = \"drc\"`), or None.",
        "adapter_mnemonic": "Bazel action mnemonic for the adapter action, or empty string.",
        "adapter_progress_message": "Bazel progress message for the adapter action, or empty string.",
        "block_filler": "Of a `pool_check` that plans its pool, DefaultInfo.files_to_run of the program that fills the tool's `config` for each block, which a block's sign-off reports run and give the run's output in place of `config`; None otherwise.",
        "circuit_mnemonic": "Bazel action mnemonic for circuit-only mode, or empty string.",
        "circuit_mode": "Whether this tool can run on a schematic circuit without a layout.",
        "circuit_progress_message": "Bazel progress message for circuit-only mode, or empty string.",
        "config": "Depset of configuration Files passed to this tool.",
        "config_estimates": "Sorted unique list of `PdkEstimateInfo` providers taken by this tool's `config` targets (`PdkCheckConfigInfo`) and `block_filler`'s `estimates`.",
        "config_hazards": "Sorted unique list of `ledare.HazardAnswers` hazard names (`answers` values) filled by this tool's `config` targets (`PdkCheckConfigInfo`) or `block_filler`.",
        "decks": "DrcConfigInfo of the configured DRC decks (`shape = \"drc\"`), or None.",
        "estimates": "Of a tool with a `block_filler`, the `PdkEstimateInfo`s of the PDK package's estimates that fill its configuration after those that its pool's planning reads, in their names' order; empty otherwise.",
        "label": "Canonical Label of the `ledare_check_tool` target.",
        "memory_mb": "Memory reservation in MB as the tool states it: 512 or 1024, or 0 for the runner's default, 512; a block's sign-off reports fault the run of a tool that states another, so that no other run fails with it.",
        "mnemonic": "Bazel action mnemonic for this tool's primary action.",
        "plans_pool": "Pool kind that this tool's check plans, or empty string.",
        "program": "DefaultInfo.files_to_run of the check executable.",
        "progress_message": "Bazel progress message for this tool's primary action, or empty string.",
        "readings": "Of a `pool_check`, the key of the pool's readings file that its program reads, by which its run's report is named; empty string otherwise.",
        "reads_cells": "Whether this tool reads the layout's drawn cells.",
        "reads_children": "Whether this tool reads placed children's listed exceptions or cells.",
        "reads_circuit": "Whether this tool reads the block's circuit.",
        "reads_periods": "Whether this `pool_check` reads activities' period plots from the pool's results.",
        "reads_pools": "List of pool kinds (subset of `POOL_KINDS`) whose readings this tool reads.",
        "shape": "Tool shape: one of `\"drc\"`, `\"signoff\"`, or `\"pool_check\"`.",
    },
)

PdkPoolInfo = provider(
    doc = "A layout simulation pool listed by a PDK, returned by `ledare_pool`.",
    fields = {
        "estimates": "Sorted unique list of estimate names that this pool's planning reads.",
        "figures": "Depset of configuration or answers Files that this pool's planning reads.",
        "kind": "Toolbox pool kind: `\"electromigration\"` or `\"channel\"`.",
        "label": "Canonical Label of the `ledare_pool` target.",
        "opt_out_key": "Exceptions key by which a block opts out of this pool, or empty string.",
        "planner": "DefaultInfo.files_to_run of the pool's planner, which plans pools of its `kind` (`PdkPoolProgramInfo.plans`) and which the pool's rounds run.",
        "readings_program": "Of an `electromigration` pool, DefaultInfo.files_to_run of the readings' program, which reads the pools' results (`PdkPoolProgramInfo.reads`) and which a block's readings action runs; None of a `channel` pool.",
        "readings_reads": "Of an `electromigration` pool, the pool kinds whose results its `readings_program` reads (`PdkPoolProgramInfo.reads`), which `ledare_pdk` holds to those that its listed checks' readings need; empty of a `channel` pool.",
    },
)

PdkPoolProgramInfo = provider(
    doc = """What one of the toolbox's layout-pool programs does, which it states
and `ledare_pool` holds a pool entry's `planner` and `readings_program` to: a
planner of one kind of pool given another's would plan the wrong measurements,
and the framework's rounds and readings action, which take their programs from
the PDK's pool entry, keep no default of their own to hold it to
(proposals/done/pdk_packages.md, "Step 2's toolbox split", 2.13).""",
    fields = {
        "plans": "Of a planner, the pool kind (one of `POOL_KINDS`) whose rounds it plans; empty string of the readings' program.",
        "reads": "Of the readings' program, the pool kinds whose results its action reads; empty list of a planner.",
    },
)

PdkEstimateInfo = provider(
    doc = "One estimate declared by a PDK package, returned by `ledare_estimate`.",
    fields = {
        "answers": "For `fills == \"signoff\"`, the `ledare.HazardAnswers` field whose answer this estimate fills; empty string for `mismatch` and `stress`.",
        "coefficients": "For `fills == \"stress\"`, the compiled `_coefficients.binpb` File; otherwise None.",
        "figures": "List of named sub-figure keys when this estimate holds several figures; empty for a single figure or a rule.",
        "file": "Compiled read-part `.binpb` File of this estimate.",
        "fills": "What this estimate fills: `\"mismatch\"`, `\"stress\"`, or `\"signoff\"`.",
        "label": "Canonical Label of the `ledare_estimate` target.",
        "name": "Estimate name (matching `estimated_[a-z][a-z0-9_]*`).",
        "plans": "Whether a layout simulation pool's planning reads this estimate.",
        "readers": "Sorted unique list of readers: `[\"simulator\"]` for `mismatch`/`stress`, or check entry key(s) (or `\"matching\"`) for `signoff`.",
        "unit": "Unit of the estimate's figure(s), or empty string for a rule.",
    },
)

PdkCheckInfo = provider(
    doc = "One check entry in a PDK's list, returned by `ledare_check`.",
    fields = {
        "basis": "Default basis for this check's items: `\"rule\"` or `\"guideline\"`.",
        "circuit_mode": "Whether this entry is answered in circuit-only mode, the circuit-only sign-off of a target without a layout.",
        "item_basis": "Dict mapping specific item name to `\"rule\"` or `\"guideline\"`.",
        "key": "Exceptions key by which blocks name this check (defaults to target name).",
        "kind": "Entry kind: `\"tool\"`, `\"unimplemented\"`, or `\"spec_held\"`.",
        "label": "Canonical Label of the `ledare_check` target.",
        "left_out": "List of `struct(what = <str>, reason = <str>, guideline = <bool>)` omissions shown in the sign-off table.",
        "opt_out": "Whether a block may opt out of this check in `unchecked`.",
        "opt_out_follows": "Key of the check or pool opt-out whose `unchecked` entry opts out of this check too, or empty string.",
        "purposes": "Guideline purposes for a `tool` check (`SPEC_HELD_PURPOSES`, in display order), or empty list.",
        "reads_layout": "Whether this check reads a layout.",
        "reads_spec": "Whether this check reads the spec's reports.",
        "shortfall_uses_figure": "Whether an accepted shortfall states `at_most`, a ratio to a PDK figure.",
        "source": "Source citation for this entry, or empty string.",
        "spec_held": "When `kind == \"spec_held\"`, `struct(holds, source, ledger_key, purposes)`; otherwise None.",
        "title": "Human-readable title for the sign-off table.",
        "tool": "When `kind == \"tool\"`, the `PdkCheckToolInfo` provider; otherwise None.",
        "unfinished": "Whether a listed shortfall of this check marks a block unfinished.",
        "unimplemented_reason": "When `kind == \"unimplemented\"`, the reason string; otherwise empty string.",
    },
)

def _canonical_name(label):
    return "//%s:%s" % (label.package, label.name) if not label.repo_name else str(label)

def _textproto_str(value):
    return (
        '"' +
        value
            .replace("\\", "\\\\")
            .replace('"', '\\"')
            .replace("\n", "\\n")
            .replace("\r", "\\r")
            .replace("\t", "\\t") +
        '"'
    )

def _line_break(text):
    for ch, name in _LINE_BREAKS.items():
        if ch in text:
            return name
    return None

def _check_text(label, attr_name, value, allow_empty = False):
    if not value:
        if allow_empty:
            return value
        fail("%s: %s must not be empty" % (label, attr_name))
    if value != value.strip():
        fail("%s: %s must not have leading or trailing whitespace, got %r" % (label, attr_name, value))
    brk = _line_break(value)
    if brk != None:
        fail("%s: %s must be a single line (contains %s)" % (label, attr_name, brk))
    return value

def _validate_check_key(label, attr_name, key):
    _check_text(label, attr_name, key)
    if key.startswith("_"):
        fail("%s: %s %r must not begin with '_': Bazel hides output groups starting with '_'" % (
            label,
            attr_name,
            key,
        ))
    if key in RESERVED_CHECK_KEYS:
        fail("%s: %s %r is reserved by Ledare (%s)" % (
            label,
            attr_name,
            key,
            RESERVED_CHECK_KEYS[key],
        ))
    for prefix, reason in RESERVED_CHECK_KEY_PREFIXES.items():
        if key.startswith(prefix):
            fail("%s: %s %r uses prefix %r, which is reserved by Ledare (%s)" % (
                label,
                attr_name,
                key,
                prefix,
                reason,
            ))
    for suffix, reason in RESERVED_CHECK_KEY_SUFFIXES.items():
        if key.endswith(suffix):
            fail("%s: %s %r uses suffix %r, which is reserved by Ledare (%s)" % (
                label,
                attr_name,
                key,
                suffix,
                reason,
            ))
    if key[0] not in _KEY_FIRST_CHARS or any([ch not in _KEY_CHARS for ch in key.elems()]):
        fail("%s: %s %r must match [a-z][a-z0-9_]* (needed for --test_filter and Bazel output groups)" % (
            label,
            attr_name,
            key,
        ))
    return key

def _check_unique_list(label, attr_name, values, allowed = None, sort = False):
    seen = {}
    ordered = []
    for value in values:
        _check_text(label, attr_name, value)
        if value in seen:
            fail("%s: %s lists %r more than once" % (label, attr_name, value))
        if allowed != None and value not in allowed:
            fail("%s: %s names unknown entry %r (allowed: %s)" % (
                label,
                attr_name,
                value,
                ", ".join(allowed),
            ))
        seen[value] = True
        ordered.append(value)
    return sorted(ordered) if sort else ordered

_DIGITS = "0123456789"

def _natural_key(text):
    """A sort key that compares runs of digits as numbers.

    So `MP.3` < `MP.6` < `MP.12`. Each run is `(0, 0, text)` or
    `(1, number, "")`, so that elements at one position always compare values
    of one type.
    """
    key = []
    run = ""
    digits = False
    for char in text.elems():
        is_digit = char in _DIGITS
        if run and is_digit != digits:
            key.append((1, int(run), "") if digits else (0, 0, run))
            run = ""
        run += char
        digits = is_digit
    if run:
        key.append((1, int(run), "") if digits else (0, 0, run))
    return key

def parse_omissions(label, rules_attr, guidelines_attr, rules_dict, guidelines_dict):
    """Validates and normalizes rule-level and guideline-level omission dicts.

    Args:
      label: Target label for diagnostics.
      rules_attr: Attribute name for rule-level omissions.
      guidelines_attr: Attribute name for guideline-level omissions.
      rules_dict: Dict mapping subject (`what`) to rest of sentence (`reason`).
      guidelines_dict: Dict mapping subject (`what`) to rest of sentence (`reason`).

    Returns:
      List of `struct(what = <str>, reason = <str>, guideline = <bool>)`: the
      rule omissions, then the guideline omissions, each in natural order of
      their subjects (runs of digits compared as numbers, so `MP.3`, `MP.6`,
      `MP.12`), which is the order that the sign-off table gives them today. A
      dict's own order can't carry it: buildifier sorts a BUILD file's dict
      keys as strings.
    """
    omissions = []
    seen = {}
    for what, reason in sorted(rules_dict.items(), key = lambda item: _natural_key(item[0])):
        _check_text(label, rules_attr + " key", what)
        _check_text(label, "%s[%r]" % (rules_attr, what), reason)
        seen[what] = True
        omissions.append(struct(what = what, reason = reason, guideline = False))
    for what, reason in sorted(guidelines_dict.items(), key = lambda item: _natural_key(item[0])):
        _check_text(label, guidelines_attr + " key", what)
        _check_text(label, "%s[%r]" % (guidelines_attr, what), reason)
        if what in seen:
            fail("%s: %r appears in both `%s` and `%s`" % (label, what, rules_attr, guidelines_attr))
        omissions.append(struct(what = what, reason = reason, guideline = True))
    return omissions

def _ledare_check_tool_impl(ctx):
    shape = ctx.attr.shape
    mnemonic = _check_text(ctx.label, "mnemonic", ctx.attr.mnemonic)
    progress_message = _check_text(ctx.label, "progress_message", ctx.attr.progress_message, allow_empty = True)
    adapter_mnemonic = _check_text(ctx.label, "adapter_mnemonic", ctx.attr.adapter_mnemonic, allow_empty = True)
    adapter_progress_message = _check_text(
        ctx.label,
        "adapter_progress_message",
        ctx.attr.adapter_progress_message,
        allow_empty = True,
    )
    circuit_mnemonic = _check_text(ctx.label, "circuit_mnemonic", ctx.attr.circuit_mnemonic, allow_empty = True)
    circuit_progress_message = _check_text(
        ctx.label,
        "circuit_progress_message",
        ctx.attr.circuit_progress_message,
        allow_empty = True,
    )
    readings = _check_text(ctx.label, "readings", ctx.attr.readings, allow_empty = True)

    reads_pools = _check_unique_list(ctx.label, "reads_pools", ctx.attr.reads_pools, allowed = POOL_KINDS)
    plans_pool = ctx.attr.plans_pool

    if shape == "drc":
        if ctx.attr.adapter == None:
            fail("%s: shape \"drc\" requires `adapter`" % ctx.label)
        if not adapter_mnemonic:
            fail("%s: shape \"drc\" requires `adapter_mnemonic`" % ctx.label)
        if ctx.attr.decks == None:
            fail("%s: shape \"drc\" requires `decks`" % ctx.label)
        if reads_pools:
            fail("%s: shape \"drc\" cannot set `reads_pools`" % ctx.label)
        if plans_pool:
            fail("%s: shape \"drc\" cannot set `plans_pool`" % ctx.label)
        if ctx.attr.reads_periods:
            fail("%s: shape \"drc\" cannot set `reads_periods`" % ctx.label)
        if ctx.attr.circuit_mode or circuit_mnemonic or circuit_progress_message:
            fail("%s: shape \"drc\" does not support `circuit_mode`" % ctx.label)
        if readings:
            fail("%s: shape \"drc\" cannot set `readings`" % ctx.label)
    elif shape == "signoff":
        if ctx.attr.adapter != None or adapter_mnemonic or adapter_progress_message:
            fail("%s: shape \"signoff\" cannot set `adapter`, `adapter_mnemonic`, or `adapter_progress_message`" % ctx.label)
        if ctx.attr.decks != None:
            fail("%s: shape \"signoff\" cannot set `decks`" % ctx.label)
        if reads_pools:
            fail("%s: shape \"signoff\" cannot set `reads_pools`" % ctx.label)
        if plans_pool:
            fail("%s: shape \"signoff\" cannot set `plans_pool`" % ctx.label)
        if ctx.attr.reads_periods:
            fail("%s: shape \"signoff\" cannot set `reads_periods`" % ctx.label)
        if (circuit_mnemonic or circuit_progress_message) and not ctx.attr.circuit_mode:
            fail("%s: `circuit_mnemonic` and `circuit_progress_message` require `circuit_mode = True`" % ctx.label)
        if readings:
            fail("%s: shape \"signoff\" cannot set `readings`" % ctx.label)
    elif shape == "pool_check":
        if ctx.attr.adapter != None or adapter_mnemonic or adapter_progress_message:
            fail("%s: shape \"pool_check\" cannot set `adapter`, `adapter_mnemonic`, or `adapter_progress_message`" % ctx.label)
        if ctx.attr.decks != None:
            fail("%s: shape \"pool_check\" cannot set `decks`" % ctx.label)
        if circuit_mnemonic or circuit_progress_message:
            fail("%s: shape \"pool_check\" cannot set `circuit_mnemonic` or `circuit_progress_message`" % ctx.label)
        if not reads_pools:
            fail("%s: shape \"pool_check\" requires non-empty `reads_pools`" % ctx.label)
        if plans_pool and plans_pool not in reads_pools:
            fail("%s: `plans_pool` %r must also appear in `reads_pools` (%s)" % (
                ctx.label,
                plans_pool,
                ", ".join(reads_pools),
            ))
        if ctx.attr.circuit_mode and ctx.attr.reads_cells:
            fail("%s: shape \"pool_check\" with `reads_cells = True` cannot support `circuit_mode = True`" % ctx.label)
        if ctx.attr.circuit_mode and plans_pool:
            fail("%s: shape \"pool_check\" with `plans_pool` cannot support `circuit_mode = True`" % ctx.label)
        if ctx.attr.circuit_mode and readings == "electromigration":
            fail("%s: shape \"pool_check\" with `readings = \"electromigration\"` cannot support `circuit_mode = True` (a circuit-only pool meters only PDK resistors)" % ctx.label)
        if not readings:
            fail("%s: shape \"pool_check\" requires `readings`, the key of the pool's readings file that its program reads" % ctx.label)
        if readings not in POOL_READINGS:
            fail("%s: `readings` %r is none of the readings that the pools' readings program writes (%s)" % (
                ctx.label,
                readings,
                ", ".join(POOL_READINGS),
            ))
        for pool in POOL_READINGS_POOLS[readings]:
            if pool not in reads_pools:
                fail("%s: `readings` %r requires pool %r in `reads_pools` (%s)" % (
                    ctx.label,
                    readings,
                    pool,
                    ", ".join(reads_pools),
                ))

        # The program states the readings that it reads, as each of the
        # toolbox's does (`check_program`), forwarded through Ledare's
        # `exec_program`; a program that states none, as a PDK's own wrapper,
        # is held at its run alone, where every pool family's program
        # refuses a readings file whose kind is missing or another's
        # (`PoolReadings.kind`; proposals/done/pdk_packages.md, "Step 2's toolbox
        # split", What is left to decide, 2).
        program = ctx.attr.program
        if PdkCheckProgramInfo in program:
            owner = program[PdkCheckProgramInfo].program
            own = program[PdkCheckProgramInfo].readings
            if own != readings:
                fail("%s: its program, Ledare's %s, reads the %r readings, not %r" % (ctx.label, owner, own, readings))

    # A configuration filled for each block, with the estimates of the pool
    # that the tool plans as the block takes them, and then the tool's own:
    # the electromigration check's (proposals/done/pdk_packages.md, "Step 2's
    # toolbox split", 2.16).
    estimates = [target[PdkEstimateInfo] for target in ctx.attr.estimates]
    if ctx.attr.block_filler != None:
        if shape != "pool_check" or not plans_pool:
            fail("%s: `block_filler` fills the configuration with the estimates of the pool that the tool plans: it requires shape \"pool_check\" and `plans_pool`" % ctx.label)
        if not ctx.files.config:
            fail("%s: `block_filler` fills the tool's `config`, which is empty" % ctx.label)
        seen_estimates = {}
        for est in estimates:
            if est.fills != "signoff":
                fail("%s: estimate %r fills %r, not \"signoff\"" % (ctx.label, est.name, est.fills))
            if est.plans:
                fail("%s: estimate %r is one that a pool's planning reads, which the block filler takes from the pool's entry, as the block takes it" % (ctx.label, est.name))
            if est.answers != readings:
                fail("%s: estimate %r answers %r, not the tool's %r" % (ctx.label, est.name, est.answers, readings))
            if est.name in seen_estimates:
                fail("%s: estimates lists %r more than once (%s and %s)" % (
                    ctx.label,
                    est.name,
                    seen_estimates[est.name].label,
                    est.label,
                ))
            seen_estimates[est.name] = est
    elif estimates:
        fail("%s: `estimates` fill a configuration for each block, which requires `block_filler`" % ctx.label)

    # Hazards filled and estimates taken by this tool's `config` targets
    # (`PdkCheckConfigInfo`) and `block_filler`, so `ledare_pdk` can hold
    # every listed tool's estimates equal to the PDK's.
    # For `signoff` and `pool_check` tools (whose configurations hold sign-off
    # answers), the program must provide `PdkCheckProgramInfo` stating the
    # hazards its configuration answers, every `config` target must provide
    # `PdkCheckConfigInfo`, and the union of their declared `hazards` must
    # equal the program's `hazards`. DRC's judge `config` holds no sign-off
    # estimates and is left out.
    config_hazards = {}
    config_estimates_by_name = {}
    runner = ctx.attr.program[DefaultInfo].files_to_run
    if shape != "drc":
        if PdkCheckProgramInfo not in ctx.attr.program:
            fail("%s: `program` %s does not provide `PdkCheckProgramInfo`; a %r tool's program must state the hazards its configuration answers (use a toolbox report program, as in ledare/toolbox/signoff/tools.bzl)" % (
                ctx.label,
                ctx.attr.program.label,
                shape,
            ))
        program_info = ctx.attr.program[PdkCheckProgramInfo]
        if shape == "signoff" and program_info.readings:
            fail("%s: shape \"signoff\" cannot use pool-check program %s (reads %r)" % (
                ctx.label,
                program_info.program,
                program_info.readings,
            ))
        if program_info.runner != None:
            runner = program_info.runner
        expected_hazards = sorted(program_info.hazards)
        expected_hazards_set = {hazard: True for hazard in expected_hazards}
        if ctx.attr.block_filler != None and readings not in expected_hazards_set:
            fail("%s: `block_filler` fills hazard %r, which program %s does not answer (%r)" % (
                ctx.label,
                readings,
                program_info.program,
                expected_hazards,
            ))
        for target in ctx.attr.config:
            if PdkCheckConfigInfo not in target:
                fail("%s: `config` target %s does not provide `PdkCheckConfigInfo`; use a toolbox configuration rule (for example `voltages_config`, `diode_bias_config`, `resistor_currents_config`, `poly_currents_config`, `hot_carriers_config`, `electromigration_config`, or `signoff_tool`), or `check_config` for a configuration file that fills no hazard" % (
                    ctx.label,
                    target.label,
                ))
            cfg = target[PdkCheckConfigInfo]
            if expected_hazards and not cfg.hazards:
                fail("%s: `config` target %s declares no hazards, but program %s answers %r (every config of a hazard-answering program must come from a configuration rule declaring hazards)" % (
                    ctx.label,
                    target.label,
                    program_info.program,
                    expected_hazards,
                ))
            for hazard in cfg.hazards:
                if hazard not in expected_hazards_set:
                    fail("%s: `config` target %s fills hazard %r, which program %s does not answer (%r)" % (
                        ctx.label,
                        target.label,
                        hazard,
                        program_info.program,
                        expected_hazards,
                    ))
                config_hazards[hazard] = True
            for est in cfg.estimates:
                if est.fills != "signoff":
                    fail("%s: config %s takes estimate %r (%s) that fills %r, not \"signoff\"" % (
                        ctx.label,
                        target.label,
                        est.name,
                        est.label,
                        est.fills,
                    ))
                existing = config_estimates_by_name.get(est.name)
                if existing != None and existing.label != est.label:
                    fail("%s: config targets take estimate %r from more than one target (%s and %s)" % (
                        ctx.label,
                        est.name,
                        existing.label,
                        est.label,
                    ))
                config_estimates_by_name[est.name] = est
        actual_hazards = sorted(config_hazards)
        if actual_hazards != expected_hazards:
            fail("%s: `config` fills hazards %r, but program %s answers %r" % (
                ctx.label,
                actual_hazards,
                program_info.program,
                expected_hazards,
            ))
        if ctx.attr.block_filler != None:
            for est in estimates:
                existing = config_estimates_by_name.get(est.name)
                if existing != None and existing.label != est.label:
                    fail("%s: `estimates` and `config` take estimate %r from more than one target (%s and %s)" % (
                        ctx.label,
                        est.name,
                        existing.label,
                        est.label,
                    ))
                config_estimates_by_name[est.name] = est

    return [
        DefaultInfo(files = depset(ctx.files.config)),
        PdkCheckToolInfo(
            adapter = ctx.attr.adapter[DefaultInfo].files_to_run if ctx.attr.adapter != None else None,
            adapter_mnemonic = adapter_mnemonic,
            adapter_progress_message = adapter_progress_message,
            block_filler = ctx.attr.block_filler[DefaultInfo].files_to_run if ctx.attr.block_filler != None else None,
            circuit_mnemonic = circuit_mnemonic,
            circuit_mode = ctx.attr.circuit_mode,
            circuit_progress_message = circuit_progress_message,
            config = depset(ctx.files.config),
            config_estimates = [config_estimates_by_name[name] for name in sorted(config_estimates_by_name)],
            config_hazards = sorted(config_hazards),
            decks = ctx.attr.decks[DrcConfigInfo] if ctx.attr.decks != None else None,
            estimates = sorted(estimates, key = lambda est: est.name),
            label = ctx.label,
            memory_mb = ctx.attr.memory_mb,
            mnemonic = mnemonic,
            plans_pool = plans_pool,
            program = runner,
            progress_message = progress_message,
            reads_cells = ctx.attr.reads_cells,
            reads_children = ctx.attr.reads_children,
            reads_circuit = ctx.attr.reads_circuit,
            reads_periods = ctx.attr.reads_periods,
            reads_pools = reads_pools,
            readings = readings,
            shape = shape,
        ),
    ]

ledare_check_tool = rule(
    implementation = _ledare_check_tool_impl,
    doc = """Declares a configured sign-off check tool returning `PdkCheckToolInfo`.

Multiple `ledare_check` entries that name the same `ledare_check_tool` target
share one run. Step 2's tool shapes are closed to the three toolbox program
shapes: `drc`, `signoff`, and `pool_check`.
""",
    attrs = {
        "adapter": attr.label(
            executable = True,
            cfg = "exec",
            doc = "Second-stage adapter executable (required for `shape = \"drc\"`, refused otherwise).",
        ),
        "adapter_mnemonic": attr.string(
            doc = "Bazel action mnemonic for the `adapter` action (`shape = \"drc\"` only).",
        ),
        "adapter_progress_message": attr.string(
            doc = "Bazel progress message for the `adapter` action (`shape = \"drc\"` only).",
        ),
        "block_filler": attr.label(
            executable = True,
            cfg = "exec",
            doc = "Of a `pool_check` that plans its pool: the program that fills the tool's `config` for each block, which a block's sign-off reports run once a block (`--pdk`, `--config` of each of `config`, `--planned` of each estimate of the pool's entry, `--estimate` of each of `estimates`, `--taken-estimates` of the block's file of what it takes of the planned ones, `--out`) and give the run's output in place of `config`.",
        ),
        "circuit_mnemonic": attr.string(
            doc = "Bazel action mnemonic for circuit-only mode (`shape = \"signoff\"` with `circuit_mode = True`).",
        ),
        "circuit_mode": attr.bool(
            default = False,
            doc = "Whether this tool can run on a schematic circuit alone, for the circuit-only sign-off of a target without a layout.",
        ),
        "circuit_progress_message": attr.string(
            doc = "Bazel progress message for circuit-only mode (`shape = \"signoff\"` with `circuit_mode = True`).",
        ),
        "config": attr.label_list(
            allow_files = True,
            doc = "Configuration files read by this tool's program, or, of a `drc` tool, by its judge alone: its figures or rules, compiled.",
        ),
        "decks": attr.label(
            providers = [DrcConfigInfo],
            doc = "DRC deck configuration (`DrcConfigInfo` from `drc_config` in `//third_party/drc:defs.bzl`) read by the runner (required for `shape = \"drc\"`, refused otherwise). Separate from `config`, which only the judge reads.",
        ),
        "estimates": attr.label_list(
            providers = [PdkEstimateInfo],
            doc = "Of a tool with a `block_filler`: the PDK package's `ledare_estimate` targets that fill its configuration after the planned ones of its pool, each filling `\"signoff\"`, answering the tool's `readings` and read by no pool's planning.",
        ),
        "memory_mb": attr.int(
            default = 0,
            doc = "Memory reservation in MB: 512 or 1024, or 0 for the runner's default, 512. A block's sign-off reports fault the run of a tool that states another value, that run alone.",
        ),
        "mnemonic": attr.string(
            mandatory = True,
            doc = "Bazel action mnemonic for this tool's primary action.",
        ),
        "plans_pool": attr.string(
            values = [""] + POOL_KINDS,
            doc = "Pool kind that this tool's check plans (`shape = \"pool_check\"` only; must also appear in `reads_pools`).",
        ),
        "program": attr.label(
            mandatory = True,
            executable = True,
            cfg = "exec",
            doc = "The check executable that produces the report.",
        ),
        "progress_message": attr.string(
            doc = "Bazel progress message for this tool's primary action.",
        ),
        "readings": attr.string(
            doc = "The key of the pool's readings file that this `pool_check`'s program reads (`shape = \"pool_check\"` only, required): one of `POOL_READINGS`, and of one of Ledare's programs its own. Its run's report is named by it, whatever keys the entries that name the tool have.",
        ),
        "reads_cells": attr.bool(
            default = False,
            doc = "Whether this tool reads the layout's drawn cells.",
        ),
        "reads_children": attr.bool(
            default = False,
            doc = "Whether this tool reads placed children's listed exceptions or cells.",
        ),
        "reads_circuit": attr.bool(
            default = False,
            doc = "Whether this tool reads the block's circuit.",
        ),
        "reads_periods": attr.bool(
            default = False,
            doc = "Whether this `pool_check` reads activities' period plots from the pool's results.",
        ),
        "reads_pools": attr.string_list(
            doc = "Pool kinds (`electromigration`) whose readings this tool reads (`shape = \"pool_check\"` only).",
        ),
        "shape": attr.string(
            mandatory = True,
            values = CHECK_TOOL_SHAPES,
            doc = "Toolbox program shape: `drc`, `signoff`, or `pool_check`.",
        ),
    },
)

def _pool_program_role(ctx, attr_name):
    """The `PdkPoolProgramInfo` of `ledare_pool`'s `attr_name`, which it requires."""
    program = getattr(ctx.attr, attr_name)
    if PdkPoolProgramInfo not in program:
        fail("%s: `%s` %s states nothing of the pools that it plans or reads (`PdkPoolProgramInfo`): give the toolbox's (`electromigration_pool` of ledare/toolbox/signoff/tools.bzl)" % (
            ctx.label,
            attr_name,
            program.label,
        ))
    return program[PdkPoolProgramInfo]

def _ledare_pool_impl(ctx):
    kind = ctx.attr.kind
    opt_out_key = ctx.attr.opt_out_key
    if opt_out_key:
        _validate_check_key(ctx.label, "opt_out_key", opt_out_key)
    estimates = _check_unique_list(ctx.label, "estimates", ctx.attr.estimates, sort = True)

    # The pool's rounds run its planner, and a block's readings action the
    # electromigration pool's readings' program, which no framework default
    # holds to the pool's kind: each states what it does.
    if ctx.attr.planner == None:
        fail("%s: a pool requires `planner`, which its rounds run" % ctx.label)
    plans = _pool_program_role(ctx, "planner").plans
    if plans != kind:
        fail("%s: `planner` %s plans %s pools, not %r ones" % (
            ctx.label,
            ctx.attr.planner.label,
            repr(plans) if plans else "no",
            kind,
        ))
    reads = []
    if kind == "electromigration":
        if ctx.attr.readings_program == None:
            fail("%s: an electromigration pool requires `readings_program`, which a block's readings action runs" % ctx.label)
        reads = _pool_program_role(ctx, "readings_program").reads
        if kind not in reads:
            fail("%s: `readings_program` %s reads no %r pool's results" % (ctx.label, ctx.attr.readings_program.label, kind))
    elif ctx.attr.readings_program != None:
        fail("%s: a %r pool's readings are the electromigration pool's `readings_program`'s, so it takes none" % (ctx.label, kind))
    return [
        DefaultInfo(files = depset(ctx.files.figures)),
        PdkPoolInfo(
            estimates = estimates,
            figures = depset(ctx.files.figures),
            kind = kind,
            label = ctx.label,
            opt_out_key = opt_out_key,
            planner = ctx.attr.planner[DefaultInfo].files_to_run,
            readings_program = ctx.attr.readings_program[DefaultInfo].files_to_run if ctx.attr.readings_program != None else None,
            readings_reads = sorted(reads),
        ),
    ]

ledare_pool = rule(
    implementation = _ledare_pool_impl,
    doc = """Declares a layout simulation pool listed by a PDK, returning `PdkPoolInfo`.

A PDK lists each pool that its `pool_check` tools read. A block opts out of a
pool by its `opt_out_key` (for example `electromigration`) whether or not the
PDK also lists a check with that key. The pool's rounds run its `planner`, and
a block's readings action the electromigration pool's `readings_program`; each
states what it does of the pools (`PdkPoolProgramInfo`), as the toolbox's do
(//ledare/toolbox/signoff:tools.bzl), which this rule holds to the pool's kind.
""",
    attrs = {
        "estimates": attr.string_list(
            doc = "Names of estimates that this pool's planning reads.",
        ),
        "figures": attr.label_list(
            allow_files = True,
            doc = "Configuration or answers files that this pool's planning reads: the toolbox's planners read one, the PDK's answers file of the pools' programs, where no block compiles its own (a test's fixture).",
        ),
        "kind": attr.string(
            mandatory = True,
            values = POOL_KINDS,
            doc = "Toolbox pool kind: `electromigration`.",
        ),
        "opt_out_key": attr.string(
            doc = "Exceptions key by which a block opts out of this pool, or empty if none.",
        ),
        "planner": attr.label(
            executable = True,
            cfg = "exec",
            doc = "The planner that the pool's rounds run (required), which states that it plans pools of `kind` (`PdkPoolProgramInfo`).",
        ),
        "readings_program": attr.label(
            executable = True,
            cfg = "exec",
            doc = "Of an `electromigration` pool (required there), the readings' program that a block's readings action runs, which states that it reads the electromigration pool's results (`PdkPoolProgramInfo`).",
        ),
    },
)

def _ledare_check_impl(ctx):
    key = ctx.attr.key or ctx.label.name
    _validate_check_key(ctx.label, "key", key)
    title = _check_text(ctx.label, "title", ctx.attr.title)
    source = _check_text(ctx.label, "source", ctx.attr.source, allow_empty = True)
    basis = ctx.attr.basis

    has_tool = ctx.attr.tool != None
    has_unimplemented = bool(ctx.attr.unimplemented_reason)
    has_spec_held = bool(ctx.attr.spec_held)
    kind_count = int(has_tool) + int(has_unimplemented) + int(has_spec_held)
    if kind_count == 0:
        fail("%s: check %r must set exactly one of `tool`, `unimplemented_reason`, or `spec_held`" % (ctx.label, key))
    if kind_count > 1:
        fail("%s: check %r cannot set more than one of `tool`, `unimplemented_reason`, and `spec_held`" % (ctx.label, key))

    item_basis = {}
    for item_name, item_value in sorted(ctx.attr.item_basis.items()):
        _check_text(ctx.label, "item_basis key", item_name)
        if item_value not in CHECK_BASIS:
            fail("%s: item_basis[%r] must be one of %s, got %r" % (
                ctx.label,
                item_name,
                ", ".join(CHECK_BASIS),
                item_value,
            ))
        item_basis[item_name] = item_value

    left_out = parse_omissions(
        ctx.label,
        "left_out",
        "left_out_guidelines",
        ctx.attr.left_out,
        ctx.attr.left_out_guidelines,
    )

    ledger_key = _check_text(ctx.label, "ledger_key", ctx.attr.ledger_key, allow_empty = True)
    stated_purposes = ctx.attr.spec_held_stated_purposes
    reading_purposes = ctx.attr.spec_held_reading_purposes
    check_purposes = ctx.attr.purposes

    if has_tool:
        tool_info = ctx.attr.tool[PdkCheckToolInfo]
        if ledger_key or stated_purposes or reading_purposes:
            fail("%s: check %r with `tool` cannot set `ledger_key`, `spec_held_stated_purposes`, or `spec_held_reading_purposes`" % (
                ctx.label,
                key,
            ))
        if check_purposes:
            if basis != "guideline":
                fail("%s: check %r sets `purposes` without `basis = \"guideline\"`" % (
                    ctx.label,
                    key,
                ))
            seen_check_purposes = {}
            for purpose in check_purposes:
                if purpose not in SPEC_HELD_PURPOSES:
                    fail("%s: purposes names unknown purpose %r (allowed: %s)" % (
                        ctx.label,
                        purpose,
                        ", ".join(SPEC_HELD_PURPOSES),
                    ))
                if purpose in seen_check_purposes:
                    fail("%s: purposes names %r more than once" % (ctx.label, purpose))
                seen_check_purposes[purpose] = True
        opt_out_follows = _check_text(ctx.label, "opt_out_follows", ctx.attr.opt_out_follows, allow_empty = True)
        if opt_out_follows:
            _validate_check_key(ctx.label, "opt_out_follows", opt_out_follows)
            if not ctx.attr.opt_out:
                fail("%s: check %r sets `opt_out_follows = %r` without `opt_out = True`" % (
                    ctx.label,
                    key,
                    opt_out_follows,
                ))
            if opt_out_follows == key:
                fail("%s: check %r cannot set `opt_out_follows` to itself" % (ctx.label, key))
        if ctx.attr.circuit_mode and not tool_info.circuit_mode:
            fail("%s: check %r sets `circuit_mode = True`, but its tool %s has `circuit_mode = False`" % (
                ctx.label,
                key,
                tool_info.label,
            ))
        return [
            DefaultInfo(),
            PdkCheckInfo(
                basis = basis,
                circuit_mode = ctx.attr.circuit_mode,
                item_basis = item_basis,
                key = key,
                kind = "tool",
                label = ctx.label,
                left_out = left_out,
                opt_out = ctx.attr.opt_out,
                opt_out_follows = opt_out_follows,
                purposes = list(check_purposes),
                reads_layout = ctx.attr.reads_layout,
                reads_spec = ctx.attr.reads_spec,
                shortfall_uses_figure = ctx.attr.shortfall_uses_figure,
                source = source,
                spec_held = None,
                title = title,
                tool = tool_info,
                unfinished = ctx.attr.unfinished,
                unimplemented_reason = "",
            ),
        ]

    if has_unimplemented:
        reason = _check_text(ctx.label, "unimplemented_reason", ctx.attr.unimplemented_reason)
        if ctx.attr.unfinished:
            fail("%s: unimplemented check %r cannot set `unfinished = True`" % (ctx.label, key))
        if ctx.attr.opt_out or ctx.attr.opt_out_follows:
            fail("%s: unimplemented check %r cannot set `opt_out` or `opt_out_follows`" % (ctx.label, key))
        if ctx.attr.shortfall_uses_figure:
            fail("%s: unimplemented check %r cannot set `shortfall_uses_figure = True`" % (ctx.label, key))
        if ctx.attr.circuit_mode:
            fail("%s: unimplemented check %r cannot set `circuit_mode = True`" % (ctx.label, key))
        if item_basis:
            fail("%s: unimplemented check %r cannot set `item_basis`" % (ctx.label, key))
        if left_out:
            fail("%s: unimplemented check %r cannot set `left_out` or `left_out_guidelines`" % (ctx.label, key))
        if ledger_key or stated_purposes or reading_purposes or check_purposes:
            fail("%s: unimplemented check %r cannot set spec-held attributes or `purposes`" % (ctx.label, key))
        return [
            DefaultInfo(),
            PdkCheckInfo(
                basis = basis,
                circuit_mode = False,
                item_basis = {},
                key = key,
                kind = "unimplemented",
                label = ctx.label,
                left_out = [],
                opt_out = False,
                opt_out_follows = "",
                purposes = [],
                reads_layout = ctx.attr.reads_layout,
                reads_spec = ctx.attr.reads_spec,
                shortfall_uses_figure = False,
                source = source,
                spec_held = None,
                title = title,
                tool = None,
                unfinished = False,
                unimplemented_reason = reason,
            ),
        ]

    # Spec-held guideline entry (`spec_held` set, no tool).
    if basis != "guideline":
        fail("%s: spec-held check %r must set `basis = \"guideline\"`" % (ctx.label, key))
    if not source:
        fail("%s: spec-held check %r requires `source`" % (ctx.label, key))
    if ctx.attr.unfinished:
        fail("%s: spec-held check %r cannot set `unfinished = True`" % (ctx.label, key))
    if ctx.attr.shortfall_uses_figure:
        fail("%s: spec-held check %r cannot set `shortfall_uses_figure = True`" % (ctx.label, key))
    if ctx.attr.opt_out or ctx.attr.opt_out_follows:
        fail("%s: spec-held check %r cannot set `opt_out` or `opt_out_follows`" % (ctx.label, key))
    if ctx.attr.circuit_mode:
        fail("%s: spec-held check %r cannot set `circuit_mode = True`" % (ctx.label, key))
    if item_basis:
        fail("%s: spec-held check %r cannot set `item_basis`" % (ctx.label, key))
    if left_out:
        fail("%s: spec-held check %r cannot set `left_out` or `left_out_guidelines`" % (ctx.label, key))

    if check_purposes:
        fail("%s: `spec_held` check %r uses `spec_held_stated_purposes` / `spec_held_reading_purposes`, not `purposes`" % (
            ctx.label,
            key,
        ))
    purposes = []
    seen_purposes = {}
    for purpose, manual_words in sorted(stated_purposes.items()):
        if purpose not in SPEC_HELD_PURPOSES:
            fail("%s: spec_held_stated_purposes names unknown purpose %r (allowed: %s)" % (
                ctx.label,
                purpose,
                ", ".join(SPEC_HELD_PURPOSES),
            ))
        _check_text(ctx.label, "spec_held_stated_purposes[%r]" % purpose, manual_words, allow_empty = True)
        seen_purposes[purpose] = True
        purposes.append(struct(
            purpose = purpose,
            source = "stated",
            reason = "",
            manual_words = manual_words,
        ))
    for purpose, reason in sorted(reading_purposes.items()):
        if purpose not in SPEC_HELD_PURPOSES:
            fail("%s: spec_held_reading_purposes names unknown purpose %r (allowed: %s)" % (
                ctx.label,
                purpose,
                ", ".join(SPEC_HELD_PURPOSES),
            ))
        if purpose in seen_purposes:
            fail("%s: purpose %r appears in both `spec_held_stated_purposes` and `spec_held_reading_purposes`" % (
                ctx.label,
                purpose,
            ))
        _check_text(ctx.label, "spec_held_reading_purposes[%r]" % purpose, reason)
        purposes.append(struct(
            purpose = purpose,
            source = "package_reading",
            reason = reason,
            manual_words = "",
        ))
    purposes = sorted(purposes, key = lambda p: p.purpose)

    return [
        DefaultInfo(),
        PdkCheckInfo(
            basis = basis,
            circuit_mode = False,
            item_basis = {},
            key = key,
            kind = "spec_held",
            label = ctx.label,
            left_out = [],
            opt_out = False,
            opt_out_follows = "",
            purposes = [],
            reads_layout = False,
            reads_spec = True,
            shortfall_uses_figure = False,
            source = source,
            spec_held = struct(
                holds = ctx.attr.spec_held,
                source = source,
                ledger_key = ledger_key,
                purposes = purposes,
            ),
            title = title,
            tool = None,
            unfinished = False,
            unimplemented_reason = "",
        ),
    ]

ledare_check = rule(
    implementation = _ledare_check_impl,
    doc = """Declares one entry in a PDK's list of checks, returning `PdkCheckInfo`.

Each entry states its exceptions key (defaulting to the target's name, matching
`[a-z][a-z0-9_]*`), its `title` for the sign-off table, its basis (`rule` or
`guideline`, with optional per-item overrides in `item_basis`), its exceptions
traits, any omission words (`left_out` / `left_out_guidelines`), and exactly
one of:

- `tool`: a `ledare_check_tool` target that answers this entry;
- `unimplemented_reason`: a reason explaining why nothing checks it yet;
- `spec_held`: a `ledare.Holds` tag (`RESISTOR_SIZE` or `SUPPLY_WIRING`) for a
  guideline held by the block's spec, with no tool.
""",
    attrs = {
        "basis": attr.string(
            default = "rule",
            values = CHECK_BASIS,
            doc = "Default basis for items of this check: `rule` or `guideline`.",
        ),
        "circuit_mode": attr.bool(
            default = False,
            doc = "Whether this entry is answered in circuit-only mode, the circuit-only sign-off of a target without a layout; requires `tool` with `circuit_mode = True`.",
        ),
        "item_basis": attr.string_dict(
            doc = "Per-item basis overrides mapping item name to `rule` or `guideline`.",
        ),
        "key": attr.string(
            doc = "Exceptions key for this check (matching `[a-z][a-z0-9_]*`). Defaults to the target's name (`ctx.label.name`).",
        ),
        "ledger_key": attr.string(
            doc = "Manual ledger key for a `spec_held` guideline entry.",
        ),
        "left_out": attr.string_dict(
            doc = "Rule-level omissions shown on this entry's sign-off table line, mapping subject (`what`) to rest of sentence (`reason`).",
        ),
        "left_out_guidelines": attr.string_dict(
            doc = "Guideline-level omissions shown on this entry's sign-off table line, mapping subject (`what`) to rest of sentence (`reason`).",
        ),
        "opt_out": attr.bool(
            default = False,
            doc = "Whether a block may opt out of this check in `unchecked`.",
        ),
        "opt_out_follows": attr.string(
            doc = "Key of the check or pool opt-out whose `unchecked` entry opts out of this check too (requires `opt_out = True`).",
        ),
        "purposes": attr.string_list(
            doc = "Guideline purposes for a `tool` check with `basis = \"guideline\"` (`SPEC_HELD_PURPOSES`, in display order), shown in the sign-off table's Guidelines part.",
        ),
        "reads_layout": attr.bool(
            default = True,
            doc = "Whether this check reads a layout (so a target without a layout lists none of it, unless it runs on a circuit alone, `circuit_mode`, in that target's circuit-only sign-off).",
        ),
        "reads_spec": attr.bool(
            default = False,
            doc = "Whether this check reads the spec's reports.",
        ),
        "shortfall_uses_figure": attr.bool(
            default = False,
            doc = "Whether an accepted shortfall states `at_most`, a ratio to a PDK figure.",
        ),
        "source": attr.string(
            doc = "Documentation citation for this entry (required for `spec_held`).",
        ),
        "spec_held": attr.string(
            values = [""] + SPEC_HELD_HOLDS,
            doc = "Spec `holds` tag (`RESISTOR_SIZE` or `SUPPLY_WIRING`) for a guideline held by the block's spec, with no tool.",
        ),
        "spec_held_reading_purposes": attr.string_dict(
            doc = "Package-reading purpose attributions for a `spec_held` entry, mapping purpose name to non-empty rationale.",
        ),
        "spec_held_stated_purposes": attr.string_dict(
            doc = "Manual-stated purpose attributions for a `spec_held` entry, mapping purpose name to short manual phrase (or empty string).",
        ),
        "title": attr.string(
            mandatory = True,
            doc = "Human-readable title for this check in the sign-off table.",
        ),
        "tool": attr.label(
            providers = [PdkCheckToolInfo],
            doc = "The `ledare_check_tool` target that answers this entry.",
        ),
        "unfinished": attr.bool(
            default = False,
            doc = "Whether a listed shortfall of this check marks a block unfinished.",
        ),
        "unimplemented_reason": attr.string(
            doc = "Reason why this check matters on the PDK but has nothing checking it yet.",
        ),
    },
)

def _validate_estimate_name(label, name):
    _check_text(label, "estimate_name", name)
    if not name.startswith("estimated_"):
        fail("%s: estimate_name %r must match estimated_[a-z][a-z0-9_]*" % (label, name))
    suffix = name.removeprefix("estimated_")
    if not suffix or suffix[0] not in _KEY_FIRST_CHARS or any([ch not in _KEY_CHARS for ch in suffix.elems()]):
        fail("%s: estimate_name %r must match estimated_[a-z][a-z0-9_]*" % (label, name))
    return name

def _ledare_estimate_impl(ctx):
    est_name = _validate_estimate_name(ctx.label, ctx.attr.estimate_name or ctx.label.name)
    fills = ctx.attr.fills
    figures = _check_unique_list(ctx.label, "figures", ctx.attr.figures)
    unit = _check_text(ctx.label, "unit", ctx.attr.unit, allow_empty = True)
    plans = ctx.attr.plans
    readers = _check_unique_list(ctx.label, "readers", ctx.attr.readers, sort = True)
    answers = _check_text(ctx.label, "answers", ctx.attr.answers, allow_empty = True)
    coefficients = ctx.file.coefficients

    if not readers:
        fail("%s: estimate %r must list at least one entry in `readers`" % (ctx.label, est_name))

    if fills in ("mismatch", "stress"):
        if readers != ["simulator"]:
            fail("%s: %s estimate %r must set `readers = [\"simulator\"]`, got %r" % (
                ctx.label,
                fills,
                est_name,
                readers,
            ))
        if figures:
            fail("%s: %s estimate %r cannot set `figures` (it has a single figure)" % (ctx.label, fills, est_name))
        if not unit:
            fail("%s: %s estimate %r requires a non-empty `unit`" % (ctx.label, fills, est_name))
        if plans:
            fail("%s: %s estimate %r cannot set `plans = True`" % (ctx.label, fills, est_name))
        if answers:
            fail("%s: %s estimate %r cannot set `answers`" % (ctx.label, fills, est_name))
        if fills == "stress" and coefficients == None:
            fail("%s: stress estimate %r requires `coefficients`" % (ctx.label, est_name))
        if fills == "mismatch" and coefficients != None:
            fail("%s: mismatch estimate %r cannot set `coefficients`" % (ctx.label, est_name))
    else:
        if coefficients != None:
            fail("%s: signoff estimate %r cannot set `coefficients`" % (ctx.label, est_name))
        for reader in readers:
            if reader == "simulator":
                fail("%s: signoff estimate %r cannot name \"simulator\" in `readers`" % (ctx.label, est_name))
            if reader != "matching":
                _validate_check_key(ctx.label, "readers", reader)
        if figures and not unit:
            fail("%s: estimate %r sets `figures` without `unit` (a rule has no figures)" % (ctx.label, est_name))
        if plans and (figures or not unit):
            fail("%s: estimate %r with `plans = True` must have a single figure and a non-empty `unit`" % (
                ctx.label,
                est_name,
            ))
        if not answers:
            if len(readers) == 1:
                answers = readers[0]
            else:
                fail("%s: estimate %r names multiple `readers` (%s) and must set `answers`" % (
                    ctx.label,
                    est_name,
                    ", ".join(readers),
                ))
        if answers not in ESTIMATE_ANSWER_FIELDS:
            fail("%s: estimate %r has unknown `answers` %r (known: %s)" % (
                ctx.label,
                est_name,
                answers,
                ", ".join(ESTIMATE_ANSWER_FIELDS),
            ))

    files = [ctx.file.file] + ([coefficients] if coefficients != None else [])
    return [
        DefaultInfo(
            files = depset(files),
            runfiles = ctx.runfiles(files = files),
        ),
        PdkEstimateInfo(
            answers = answers,
            coefficients = coefficients,
            figures = figures,
            file = ctx.file.file,
            fills = fills,
            label = ctx.label,
            name = est_name,
            plans = plans,
            readers = readers,
            unit = unit,
        ),
    ]

ledare_estimate = rule(
    implementation = _ledare_estimate_impl,
    doc = """Declares one PDK package estimate, returning `PdkEstimateInfo`.

Each estimate names what it fills (`mismatch`, `stress`, or `signoff`), any
named sub-figures, its unit (empty for a rule), whether a simulation pool's
planning reads it, the check entry key(s) (or `"matching"`, or `"simulator"`)
that read it, and its compiled `.binpb` file (plus `coefficients` for
`fills = "stress"`).
""",
    attrs = {
        "answers": attr.string(
            doc = "For `fills = \"signoff\"`, the `ledare.HazardAnswers` field whose answer this estimate fills. Defaults to the sole entry of `readers`; required when `readers` has multiple entries.",
        ),
        "coefficients": attr.label(
            allow_single_file = [".binpb"],
            doc = "Compiled stress-coefficients `.binpb` file (required for `fills = \"stress\"`, refused otherwise).",
        ),
        "estimate_name": attr.string(
            doc = "Estimate name matching `estimated_[a-z][a-z0-9_]*`. Defaults to the target's name (`ctx.label.name`).",
        ),
        "figures": attr.string_list(
            doc = "Named sub-figures when this estimate holds several (e.g. `[\"core: nmos\", ...]`); empty for a single figure or a rule.",
        ),
        "file": attr.label(
            allow_single_file = [".binpb"],
            mandatory = True,
            doc = "Compiled read-part `.binpb` file of this estimate.",
        ),
        "fills": attr.string(
            mandatory = True,
            values = ESTIMATE_FILLS,
            doc = "What this estimate fills: `mismatch`, `stress`, or `signoff`.",
        ),
        "plans": attr.bool(
            default = False,
            doc = "Whether a layout simulation pool's planning reads this estimate (`fills = \"signoff\"` only).",
        ),
        "readers": attr.string_list(
            mandatory = True,
            doc = "What reads this estimate: `[\"simulator\"]` for `mismatch`/`stress`, or check entry key(s) (or `\"matching\"`) for `signoff`.",
        ),
        "unit": attr.string(
            doc = "Unit of the estimate's figure(s), or empty string for a rule.",
        ),
    },
)

def validate_pdk_checks_and_pools(ctx, checks, pools, estimates):
    """Validates a `ledare_pdk`'s `checks`, `pools`, and `estimates` lists together.

    Enforces:
    - no reserved, `_`-prefixed, or invalid-grammar keys (defense in depth
      alongside `ledare_check` and `ledare_pool`);
    - no duplicate check keys;
    - no duplicate estimate names;
    - no duplicate pool kinds or duplicate non-empty pool opt-out keys;
    - every estimate named by a pool is declared on the PDK (`estimates`) with
      `plans = True`;
    - every pool lists the same `estimates` and `figures`, as a block's pools
      and their readings share one answers file of the pools' programs,
      compiled from those estimates (`_planned_answers` in ledare/ledare.bzl),
      and a fixture's the figures;
    - a pool's `opt_out_key` may appear as a check key only on an entry whose
      tool plans that pool;
    - at most one distinct tool plans any given pool kind (multiple entries
      sharing the same configured tool share one run);
    - every pool kind read by any check's tool is declared in `pools`;
    - every `opt_out_follows` names either a declared pool's `opt_out_key` or
      an implemented check with `opt_out = True` and no `opt_out_follows` of
      its own (no follow chains, no unimplemented targets);
    - every estimate that sets `plans = True` is named by a listed pool, whose
      planning reads it, as a block's answers file of the pools' programs is
      filled from the estimates that the pools name, so that a block's
      decline of a planned estimate always finds it there;
    - the electromigration pool's readings program reads every pool kind that
      the readings of the listed `pool_check` tools need (`POOL_READINGS_POOLS`),
      as the block's readings action gives it those pools' results;
    - every signoff estimate's `readers` name either Ledare's `"matching"`
      invariant, an implemented check key in `checks`, or (when `plans = True`)
      a declared pool's `opt_out_key`;
    - every listed check tool's configuration estimates agree with the PDK's
      declared `fills = "signoff"` estimates: each signoff estimate on the PDK
      is taken by every listed tool whose configuration fills its hazard
      (`answers`), counting a `block_filler` tool's pool entry's planned
      estimates as taken, and no tool configuration takes an estimate that the
      PDK does not declare (or from another target).

    Args:
      ctx: Rule context of `ledare_pdk`.
      checks: List of `PdkCheckInfo` providers in declaration order.
      pools: List of `PdkPoolInfo` providers in declaration order.
      estimates: Sorted list of `PdkEstimateInfo` providers declared on the PDK.
    """
    declared_estimates = {}
    for est in estimates:
        if est.name in declared_estimates:
            fail("%s: estimates lists %r more than once (%s and %s)" % (
                ctx.label,
                est.name,
                declared_estimates[est.name].label,
                est.label,
            ))
        declared_estimates[est.name] = est
    pools_by_kind = {}
    pools_by_opt_out = {}
    for pool in pools:
        if pool.kind in pools_by_kind:
            fail("%s: pools lists pool kind %r more than once (%s and %s)" % (
                ctx.label,
                pool.kind,
                pools_by_kind[pool.kind].label,
                pool.label,
            ))
        pools_by_kind[pool.kind] = pool
        if pool.opt_out_key:
            _validate_check_key(ctx.label, "pool opt_out_key", pool.opt_out_key)
            if pool.opt_out_key in pools_by_opt_out:
                fail("%s: pools lists opt_out_key %r more than once (%s and %s)" % (
                    ctx.label,
                    pool.opt_out_key,
                    pools_by_opt_out[pool.opt_out_key].label,
                    pool.label,
                ))
            pools_by_opt_out[pool.opt_out_key] = pool
        for est_name in pool.estimates:
            if est_name not in declared_estimates:
                fail("%s: pool %r (%s) names estimate %r, which this PDK does not declare" % (
                    ctx.label,
                    pool.kind,
                    pool.label,
                    est_name,
                ))
            if not declared_estimates[est_name].plans:
                fail("%s: pool %r (%s) names estimate %r (%s), which does not set `plans = True`" % (
                    ctx.label,
                    pool.kind,
                    pool.label,
                    est_name,
                    declared_estimates[est_name].label,
                ))

    if pools:
        first = pools[0]
        first_figures = sorted([f.path for f in first.figures.to_list()])
        for pool in pools[1:]:
            if pool.estimates != first.estimates:
                fail("%s: pools %s and %s list other estimates (%s and %s), but a block's pools share one answers file of their programs, filled from them" % (
                    ctx.label,
                    first.label,
                    pool.label,
                    first.estimates,
                    pool.estimates,
                ))
            if sorted([f.path for f in pool.figures.to_list()]) != first_figures:
                fail("%s: pools %s and %s list other figures, but a fixture's pools and readings share one answers file of their programs, their figures" % (
                    ctx.label,
                    first.label,
                    pool.label,
                ))

    checks_by_key = {}
    planners_by_pool = {}
    for check in checks:
        _validate_check_key(ctx.label, "check key", check.key)
        if check.key in checks_by_key:
            fail("%s: checks lists key %r more than once (%s and %s)" % (
                ctx.label,
                check.key,
                checks_by_key[check.key].label,
                check.label,
            ))
        checks_by_key[check.key] = check

        if check.tool != None:
            for pool_kind in check.tool.reads_pools:
                if pool_kind not in pools_by_kind:
                    fail("%s: check %r uses tool %s, which reads pool %r, but `pools` does not declare it" % (
                        ctx.label,
                        check.key,
                        check.tool.label,
                        pool_kind,
                    ))
            if check.tool.plans_pool:
                existing = planners_by_pool.get(check.tool.plans_pool)
                if existing != None and existing.tool.label != check.tool.label:
                    fail("%s: pool %r is planned by more than one tool (%s via check %r and %s via check %r)" % (
                        ctx.label,
                        check.tool.plans_pool,
                        existing.tool.label,
                        existing.key,
                        check.tool.label,
                        check.key,
                    ))
                if existing == None:
                    planners_by_pool[check.tool.plans_pool] = check

        if check.key in pools_by_opt_out:
            pool = pools_by_opt_out[check.key]
            if check.tool == None or check.tool.plans_pool != pool.kind:
                fail("%s: check %r uses pool %r's opt_out_key %r, which only the check that plans that pool may use" % (
                    ctx.label,
                    check.key,
                    pool.kind,
                    pool.opt_out_key,
                ))
            if check.opt_out_follows:
                fail("%s: check %r uses pool %r's opt_out_key %r and may not set `opt_out_follows` (%r)" % (
                    ctx.label,
                    check.key,
                    pool.kind,
                    pool.opt_out_key,
                    check.opt_out_follows,
                ))

    valid_opt_out_targets = {key: True for key in pools_by_opt_out}
    for check in checks:
        if check.kind == "tool" and check.opt_out and not check.opt_out_follows:
            valid_opt_out_targets[check.key] = True

    for check in checks:
        if check.opt_out_follows and check.opt_out_follows not in valid_opt_out_targets:
            fail("%s: check %r sets `opt_out_follows = %r`, which is neither a declared pool's opt_out_key nor an implemented check with `opt_out = True` and no `opt_out_follows`" % (
                ctx.label,
                check.key,
                check.opt_out_follows,
            ))

    implemented_checks = {key: True for key, check in checks_by_key.items() if check.kind == "tool"}
    for est in estimates:
        if est.fills != "signoff":
            continue
        for reader in est.readers:
            if reader == "matching" or reader in implemented_checks:
                continue
            if est.plans and reader in pools_by_opt_out:
                continue
            fail("%s: estimate %r (%s) names reader %r, which is neither \"matching\" nor an implemented check in `checks`" % (
                ctx.label,
                est.name,
                est.label,
                reader,
            ))

    # A planned estimate that no pool names would be in no block's answers
    # file of the pools' programs, which their entries' estimates fill
    # (`planned_estimate_files` in ledare/pool_answers.bzl), though a block may
    # decline or override it, as one that the planning reads.
    named = {name: True for pool in pools for name in pool.estimates}
    for est in estimates:
        if est.plans and est.name not in named:
            fail("%s: estimate %r (%s) sets `plans = True`, but no pool of `pools` names it in its `estimates`, so no pool's planning reads it" % (
                ctx.label,
                est.name,
                est.label,
            ))

    # The readings action gives the electromigration pool's readings program
    # the results of each pool that a listed check's readings need.
    em_pool = pools_by_kind.get("electromigration")
    if em_pool != None:
        for check in checks:
            if check.tool == None or check.tool.shape != "pool_check" or "electromigration" not in check.tool.reads_pools:
                continue
            for kind in POOL_READINGS_POOLS[check.tool.readings]:
                if kind not in em_pool.readings_reads:
                    fail("%s: check %r reads the %r readings, of the %s pools' results, but the electromigration pool's `readings_program` (%s) reads no %r pool's results" % (
                        ctx.label,
                        check.key,
                        check.tool.readings,
                        " and ".join([repr(k) for k in POOL_READINGS_POOLS[check.tool.readings]]),
                        em_pool.label,
                        kind,
                    ))

    # A PDK's declared sign-off estimates and its listed check tools'
    # configurations must agree: every sign-off estimate declared on the PDK
    # is taken by every listed tool whose configuration fills that estimate's
    # hazard (`answers`), and no tool configuration may take an estimate that
    # the PDK does not declare. A `block_filler` tool (electromigration) also
    # takes the planned estimates named on the pool it plans, which are counted
    # as taken without being listed twice.
    seen_tools = {}
    listed_tools = []
    for check in checks:
        if check.tool == None or check.tool.label in seen_tools:
            continue
        seen_tools[check.tool.label] = True
        listed_tools.append(check.tool)

    for tool in listed_tools:
        taken = {}
        for est in tool.config_estimates:
            if est.name not in declared_estimates:
                fail("%s: listed tool %s takes estimate %r (%s) for hazard %r, which this PDK does not declare in `estimates`" % (
                    ctx.label,
                    tool.label,
                    est.name,
                    est.label,
                    est.answers,
                ))
            if declared_estimates[est.name].label != est.label:
                fail("%s: listed tool %s takes estimate %r (hazard %r) from %s, but this PDK declares %s" % (
                    ctx.label,
                    tool.label,
                    est.name,
                    est.answers,
                    est.label,
                    declared_estimates[est.name].label,
                ))
            taken[est.name] = est
        if tool.block_filler != None and tool.plans_pool in pools_by_kind:
            for est_name in pools_by_kind[tool.plans_pool].estimates:
                taken[est_name] = declared_estimates[est_name]
        if not tool.config_hazards:
            continue
        filled_hazards = {hazard: True for hazard in tool.config_hazards}
        for est in estimates:
            if est.fills != "signoff" or est.answers not in filled_hazards:
                continue
            if est.name not in taken:
                fail("%s: estimate %r (%s) answers %r, which listed tool %s fills, but that tool's configuration does not take it" % (
                    ctx.label,
                    est.name,
                    est.label,
                    est.answers,
                    tool.label,
                ))

def _append_omissions(lines, indent, omissions):
    for omission in omissions:
        lines.append(indent + "left_out {")
        lines.append(indent + "  what: " + _textproto_str(omission.what))
        lines.append(indent + "  reason: " + _textproto_str(omission.reason))
        if omission.guideline:
            lines.append(indent + "  guideline: true")
        lines.append(indent + "}")

def write_pdk_list(ctx, pdk_name, checks, pools, estimates, invariant_left_out, list_proto, guideline_matching_rules = []):
    """Writes and compiles `<name>_list.binpb` (`ledare.PdkList`) for `ledare_pdk`.

    Args:
      ctx: Rule context of `ledare_pdk`.
      pdk_name: The PDK's short name (`PdkInfo.name`).
      checks: List of `PdkCheckInfo` providers in declaration order.
      pools: List of `PdkPoolInfo` providers in declaration order.
      estimates: Sorted list of estimate names declared on the PDK.
      invariant_left_out: Dict from Ledare invariant key to list of omission structs.
      list_proto: Target providing `ProtoInfo` for `//ledare/pdk:list_proto`.
      guideline_matching_rules: Sorted list of matching rule names whose published
        basis is a guideline on this PDK.

    Returns:
      The compiled `<name>_list.binpb` File.
    """
    lines = ["name: " + _textproto_str(pdk_name)]

    for check in checks:
        lines.append("checks {")
        lines.append("  key: " + _textproto_str(check.key))
        lines.append("  title: " + _textproto_str(check.title))
        if check.shortfall_uses_figure:
            lines.append("  shortfall_uses_figure: true")
        if check.reads_layout:
            lines.append("  reads_layout: true")
        if check.reads_spec:
            lines.append("  reads_spec: true")
        if check.opt_out:
            lines.append("  opt_out: true")
        if check.opt_out_follows:
            lines.append("  opt_out_follows: " + _textproto_str(check.opt_out_follows))
        if check.unfinished:
            lines.append("  unfinished: true")
        if check.circuit_mode:
            lines.append("  circuit_mode: true")
        lines.append("  basis: " + _BASIS_PROTO[check.basis])
        for item_name, item_basis in sorted(check.item_basis.items()):
            lines.append("  item_basis {")
            lines.append("    key: " + _textproto_str(item_name))
            lines.append("    value: " + _BASIS_PROTO[item_basis])
            lines.append("  }")
        if check.source:
            lines.append("  source: " + _textproto_str(check.source))
        for purpose in check.purposes:
            lines.append("  purposes: " + _PURPOSE_PROTO[purpose])
        _append_omissions(lines, "  ", check.left_out)
        if check.kind == "tool":
            tool = check.tool
            lines.append("  tool {")
            lines.append("    label: " + _textproto_str(_canonical_name(tool.label)))
            lines.append("    shape: " + _SHAPE_PROTO[tool.shape])
            for pool_kind in tool.reads_pools:
                lines.append("    reads_pools: " + _POOL_KIND_PROTO[pool_kind])
            if tool.plans_pool:
                lines.append("    plans_pool: " + _POOL_KIND_PROTO[tool.plans_pool])
            if tool.circuit_mode:
                lines.append("    circuit_mode: true")
            lines.append("  }")
        elif check.kind == "unimplemented":
            lines.append("  unimplemented {")
            lines.append("    reason: " + _textproto_str(check.unimplemented_reason))
            lines.append("  }")
        elif check.kind == "spec_held":
            spec_held = check.spec_held
            lines.append("  spec_held {")
            lines.append("    holds: " + spec_held.holds)
            lines.append("    source: " + _textproto_str(spec_held.source))
            if spec_held.ledger_key:
                lines.append("    ledger_key: " + _textproto_str(spec_held.ledger_key))
            for purpose in spec_held.purposes:
                lines.append("    purposes {")
                lines.append("      purpose: " + _PURPOSE_PROTO[purpose.purpose])
                if purpose.source == "stated":
                    lines.append("      source: SPEC_HELD_PURPOSE_SOURCE_STATED")
                    if purpose.manual_words:
                        lines.append("      manual_words: " + _textproto_str(purpose.manual_words))
                else:
                    lines.append("      source: SPEC_HELD_PURPOSE_SOURCE_PACKAGE_READING")
                    lines.append("      reason: " + _textproto_str(purpose.reason))
                lines.append("    }")
            lines.append("  }")
        lines.append("}")

    for pool in pools:
        lines.append("pools {")
        lines.append("  label: " + _textproto_str(_canonical_name(pool.label)))
        lines.append("  kind: " + _POOL_KIND_PROTO[pool.kind])
        if pool.opt_out_key:
            lines.append("  opt_out_key: " + _textproto_str(pool.opt_out_key))
        for est in pool.estimates:
            lines.append("  estimates: " + _textproto_str(est))
        lines.append("}")

    for est in estimates:
        lines.append("estimates {")
        lines.append("  name: " + _textproto_str(est.name))
        lines.append("  fills: " + _ESTIMATE_FILLS_PROTO[est.fills])
        for figure in est.figures:
            lines.append("  figures: " + _textproto_str(figure))
        if est.unit:
            lines.append("  unit: " + _textproto_str(est.unit))
        if est.plans:
            lines.append("  plans: true")
        for reader in est.readers:
            lines.append("  readers: " + _textproto_str(reader))
        if est.answers:
            lines.append("  answers: " + _textproto_str(est.answers))
        lines.append("}")

    for invariant_key, omissions in sorted(invariant_left_out.items()):
        if not omissions:
            continue
        lines.append("invariant_left_out {")
        lines.append("  key: " + _textproto_str(invariant_key))
        _append_omissions(lines, "  ", omissions)
        lines.append("}")

    for rule_name in guideline_matching_rules:
        lines.append("guideline_matching_rules: " + _textproto_str(rule_name))

    txtpb = ctx.actions.declare_file(ctx.label.name + "_list.txtpb")
    ctx.actions.write(txtpb, "\n".join(lines) + "\n")
    out = ctx.actions.declare_file(ctx.label.name + "_list.binpb")
    binary_proto_action(
        ctx,
        src = txtpb,
        out = out,
        message = "ledare.PdkList",
        descriptor_sets = list_proto[ProtoInfo].transitive_descriptor_sets,
    )
    return out
