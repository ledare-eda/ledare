# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds MOSFET marker figures against the DRC package's rule ledger in both
directions (docs/proposals/mosfet_classes.md, "The figures against the ledger").

Forward direction: every layer and pair named by a `MosMarker` exists in
`LayoutRules`, every figure is at least the base figure it replaces, and every
figure equals the ledger's high-voltage column figure for the cited rule (and
for the marker's own rules, e.g. DV.2, DV.3, DV.5, DV.6, DV.8).

Reverse direction: every rule in the ledger's voltage-column tables whose high-
voltage figure differs from its low-voltage figure appears in exactly one of
three disjoint lists:
  1. in the marker, at the ledger's high-voltage figure;
  2. held elsewhere, with the invariant checked directly on the descriptor/view
     (e.g. PL.2 and DF.2a on `DeviceClass`, DF.13/DF.14/LU.3/LU.4 on
     `tap_distance`, DF.6 and contacted PL.3b on `mos.dimensions`, NW.2a
     covered by NW.2b);
  3. met by no frame of `docs/proposals/mosfet_classes.md` (out of scope).

Step 1 tests this against an in-memory gf180mcuD fixture descriptor carrying
Dualgate and `thick_oxide`, plus any markers present in the shipped descriptors.
Negative tests verify that omitting a differing rule, breaking a held-elsewhere
invariant, lowering a figure below base, or disagreeing with the ledger all fail.
"""

from __future__ import annotations

import math
import unittest
from collections.abc import Callable
from decimal import Decimal
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.layout.devices import mos
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from third_party.drc import rules_pb2 as drc_rules_pb2

# Tables in gf180mcuD's rule ledger that tabulate 3.3 V vs 5 V / 6 V columns
# using `|`-separated figures.
_GF180_VOLTAGE_TABLES: frozenset[str] = frozenset(
    {
        "12_LVPWELL29_1.csv",
        "13_Nwell31.csv",
        "14_COMP33_1.csv",
        "14_COMP33_2.csv",
        "16_Poly2_42.csv",
        "55_Latch-up_152.csv",
    }
)

# A marker figure selector: either a field on `MosMarker` / its `Layer` or an
# override on `layers` / `rules` / `outside`.
FigureRef = tuple[str, ...]

# Forward map: every differing 6 V voltage-table rule held inside `dualgate` ->
# the marker field(s) that must equal its 6 V column figure.
_GF180_IN_MARKER: dict[str, tuple[FigureRef, ...]] = {
    "13_Nwell31.csv:6:NW.2b": (("layer_space", "nwell"),),
    "14_COMP33_1.csv:3:DF.1a": (("layer_width", "diff"), ("layer_width", "tap")),
    "14_COMP33_1.csv:8:DF.3a": (
        ("layer_space", "diff"),
        ("layer_space", "tap"),
        ("rule_space", "tap", "diff"),
        ("rule_space", "diff", "tap"),
    ),
    "14_COMP33_1.csv:13:DF.4c": (("rule_enclosure", "nwell", "diff"),),
    "14_COMP33_1.csv:14:DF.4d": (("rule_enclosure", "nwell", "tap"),),
    "14_COMP33_2.csv:3:DF.16": (("rule_space", "nwell", "diff"),),
    "14_COMP33_2.csv:4:DF.17": (("rule_space", "nwell", "tap"),),
    "16_Poly2_42.csv:3:PL.1": (("layer_width", "poly"),),
    "16_Poly2_42.csv:7:PL.3b": (("uncontacted_nm",),),
    "16_Poly2_42.csv:9:PL.5a": (
        ("rule_space", "poly", "diff"),
        ("rule_space", "poly", "tap"),
    ),
    "16_Poly2_42.csv:10:PL.5b": (
        ("rule_space", "poly", "diff"),
        ("rule_space", "poly", "tap"),
    ),
}

# Dualgate's own geometry rules (single-column DV.* rules).
_GF180_MARKER_OWN_RULES: dict[str, tuple[FigureRef, ...]] = {
    "15_Dualgate40_1.csv:4:DV.2": (("own_min_space",),),
    "15_Dualgate40_1.csv:5:DV.3": (("outside", "diff"), ("outside", "tap")),
    "15_Dualgate40_2.csv:2:DV.5": (("own_min_width",),),
    "15_Dualgate40_2.csv:3:DV.6": (("diffusion_enclosure_nm",),),
    "15_Dualgate40_2.csv:5:DV.8": (("poly_enclosure_nm",),),
}

# Rules with differing 6 V figures that no frame of mosfet_classes.md draws.
_GF180_OUT_OF_SCOPE: dict[str, str] = {
    "12_LVPWELL29_1.csv:3:LPW.1": "deep n-well / isolated NMOS LVPWELL spacing",
    "12_LVPWELL29_1.csv:4:LPW.2a": "deep n-well / isolated NMOS LVPWELL spacing",
    "14_COMP33_1.csv:10:DF.3c": "bipolar COMP spacing",
    "14_COMP33_1.csv:11:DF.4a": "DNWELL enclosure of LVPWELL/COMP",
    "14_COMP33_1.csv:12:DF.4b": "DNWELL enclosure of NCOMP",
    "14_COMP33_1.csv:15:DF.4e": "LVPWELL enclosure of COMP inside DNWELL",
    "14_COMP33_1.csv:16:DF.5": "LVPWELL enclosure of PCOMP tap inside DNWELL",
    "14_COMP33_1.csv:18:DF.7": "PCOMP to DNWELL spacing",
    "14_COMP33_1.csv:19:DF.8": "NCOMP to DNWELL spacing",
    "14_COMP33_2.csv:6:DF.19": "butted COMP inside high-voltage well / DNWELL",
    "16_Poly2_42.csv:12:PL.7": "bent-gate poly spacing",
    "55_Latch-up_152.csv:3:LU.1": "DNWELL latch-up distance",
    "55_Latch-up_152.csv:4:LU.1": "DNWELL latch-up distance",
    "55_Latch-up_152.csv:7:LU.2": "DNWELL latch-up distance",
    "55_Latch-up_152.csv:8:LU.2": "DNWELL latch-up distance",
}


def _um_to_nm(raw: str) -> int:
    """Convert a decimal micrometre string (e.g. '0.36') to whole nanometres."""
    nm = Decimal(raw.strip()) * Decimal(1000)
    if nm != nm.to_integral_value():
        raise ValueError(f"figure {raw!r} is not a whole number of nm")
    return int(nm)


def _column_6v(figure: str) -> str:
    """Return the 6 V (rightmost) column string from a `|`-separated figure."""
    return figure.split("|")[-1].strip()


def _load_gf180_ledger() -> drc_rules_pb2.RuleLedger:
    files = runfiles.Create()
    path = (
        files.Rlocation(own_path("third_party/drc/gf180mcuD/rules.txtpb"))
        if files is not None
        else None
    )
    if path is None or not Path(path).exists():
        raise FileNotFoundError("third_party/drc/gf180mcuD/rules.txtpb not in runfiles")
    return text_format.Parse(Path(path).read_text(), drc_rules_pb2.RuleLedger())


def _gf180_dualgate_fixture() -> pdk_pb2.Pdk:
    """gf180mcuD's descriptor extended in memory with `dualgate` (55/0) and
    `thick_oxide` pointing at it, matching `docs/proposals/mosfet_classes.md`."""
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk_testing.load("gf180mcuD").descriptor)

    layer = descriptor.layout.layers.add()
    layer.name = "dualgate"
    layer.gds.layer = 55
    layer.gds.datatype = 0
    layer.min_width_nm = 700
    layer.min_space_nm = 440

    marker = descriptor.layout.mos_markers.add()
    marker.layer = "dualgate"
    marker.diffusion_enclosure_nm = 240
    marker.poly_enclosure_nm = 400
    for target, rule_id in (
        ("diff", "DV.3"),
        ("tap", "DV.3"),
        ("poly", ""),
        ("nwell", ""),
    ):
        out = marker.outside.add()
        out.layer = target
        out.space_nm = 240
        out.rule = rule_id
    for name, width, space in (
        ("diff", 300, 360),
        ("tap", 300, 360),
        ("poly", 200, 0),
        ("nwell", 0, 1700),
    ):
        ml = marker.layers.add()
        ml.name = name
        ml.min_width_nm = width
        ml.min_space_nm = space
    for a, b, space, enc in (
        ("poly", "diff", 300, None),
        ("poly", "tap", 300, None),
        ("tap", "diff", 360, None),
        ("diff", "tap", 360, None),
        ("nwell", "diff", 600, 600),
        ("nwell", "tap", 160, 160),
    ):
        r = marker.rules.add()
        r.layer = a
        r.other = b
        r.space_nm = space
        if enc is not None:
            r.enclosure_nm = enc
    marker.uncontacted_nm = 400
    marker.own_wells = True
    marker.cites.extend(("DV.6", "DV.7", "DV.8", "PL.9"))

    entry = descriptor.layout.mos_classes.add()
    entry.device_class = "thick_oxide"
    entry.markers.append("dualgate")
    return descriptor


def _read_marker_figure(
    descriptor: pdk_pb2.Pdk, marker: pdk_pb2.MosMarker, ref: FigureRef
) -> int:
    kind = ref[0]
    layers = {layer.name: layer for layer in descriptor.layout.layers}
    if kind == "own_min_width":
        return layers[marker.layer].min_width_nm
    if kind == "own_min_space":
        return layers[marker.layer].min_space_nm
    if kind == "diffusion_enclosure_nm":
        return marker.diffusion_enclosure_nm
    if kind == "poly_enclosure_nm":
        return marker.poly_enclosure_nm
    if kind == "uncontacted_nm":
        return marker.uncontacted_nm
    if kind == "outside":
        target = ref[1]
        for out in marker.outside:
            if out.layer == target:
                return out.space_nm
        raise ValueError(f"marker {marker.layer!r} has no outside entry for {target!r}")
    if kind in ("layer_width", "layer_space"):
        target = ref[1]
        for ml in marker.layers:
            if ml.name == target:
                val = ml.min_width_nm if kind == "layer_width" else ml.min_space_nm
                if val <= 0:
                    raise ValueError(
                        f"marker {marker.layer!r} does not set {kind} for {target!r}"
                    )
                return val
        raise ValueError(f"marker {marker.layer!r} has no layers entry for {target!r}")
    if kind in ("rule_space", "rule_enclosure", "rule_extension"):
        a, b = ref[1], ref[2]
        field = {
            "rule_space": "space_nm",
            "rule_enclosure": "enclosure_nm",
            "rule_extension": "extension_nm",
        }[kind]
        for r in marker.rules:
            if r.layer == a and r.other == b and r.HasField(field):
                return int(getattr(r, field))
        raise ValueError(
            f"marker {marker.layer!r} has no {field} override for ({a!r}, {b!r})"
        )
    raise ValueError(f"unknown figure ref {ref!r}")


def _check_pl2(pdk: pdk_lib.Pdk, tech: Tech, figure_6v: str) -> None:
    nmos_um, pmos_um = figure_6v.split("/")
    expected_n, expected_p = _um_to_nm(nmos_um), _um_to_nm(pmos_um)
    thick = pdk.device_class("thick_oxide").descriptor
    if thick.nmos.min_length_nm != expected_n or thick.pmos.min_length_nm != expected_p:
        raise AssertionError(
            f"PL.2: thick_oxide min_length_nm is ({thick.nmos.min_length_nm}, "
            f"{thick.pmos.min_length_nm}), ledger asks ({expected_n}, {expected_p})"
        )


def _check_df2a(pdk: pdk_lib.Pdk, tech: Tech, figure_6v: str) -> None:
    expected = _um_to_nm(figure_6v)
    thick = pdk.device_class("thick_oxide").descriptor
    for polarity, cell in (("nmos", thick.nmos), ("pmos", thick.pmos)):
        if cell.min_finger_width_nm < expected:
            raise AssertionError(
                f"DF.2a: thick_oxide {polarity} min_finger_width_nm is "
                f"{cell.min_finger_width_nm} < {expected}"
            )


def _check_tap_distance(pdk: pdk_lib.Pdk, tech: Tech, figure_6v: str) -> None:
    expected = _um_to_nm(figure_6v)
    for space in (0.0, 1000.0, 2000.0, math.inf):
        actual = tech.tap_distance("thick_oxide", lambda _within, s=space: s)
        if actual > expected:
            raise AssertionError(
                f"tap_distance for thick_oxide at well space {space} is "
                f"{actual} > {expected}"
            )


def _check_df6_and_contacted_pl3b(pdk: pdk_lib.Pdk, tech: Tech, figure_6v: str) -> None:
    expected = _um_to_nm(figure_6v)
    view = tech.of_class("thick_oxide")
    thick = pdk.device_class("thick_oxide").descriptor
    shortest = min(thick.nmos.min_length_nm, thick.pmos.min_length_nm)
    for length in (shortest, 2 * shortest, 10 * shortest):
        dims = mos.dimensions(view, length)
        if dims.end < expected:
            raise AssertionError(
                f"DF.6: thick_oxide drawn end region at L={length} is "
                f"{dims.end} < {expected}"
            )
        if dims.shared < expected:
            raise AssertionError(
                f"DF.6 / PL.3b contacted: thick_oxide drawn shared region at "
                f"L={length} is {dims.shared} < {expected}"
            )


def _check_nw2a(pdk: pdk_lib.Pdk, tech: Tech, figure_6v: str) -> None:
    expected = _um_to_nm(figure_6v)
    view = tech.of_class("thick_oxide")
    actual = view.space("nwell")
    if actual < expected:
        raise AssertionError(f"NW.2a: thick_oxide nwell space is {actual} < {expected}")


HeldChecker = Callable[[pdk_lib.Pdk, Tech, str], None]

_GF180_HELD_ELSEWHERE: dict[str, HeldChecker] = {
    "16_Poly2_42.csv:5:PL.2": _check_pl2,
    "14_COMP33_1.csv:6:DF.2a": _check_df2a,
    "14_COMP33_1.csv:24:DF.13": _check_tap_distance,
    "14_COMP33_1.csv:25:DF.14": _check_tap_distance,
    "55_Latch-up_152.csv:11:LU.3": _check_tap_distance,
    "55_Latch-up_152.csv:12:LU.3": _check_tap_distance,
    "55_Latch-up_152.csv:15:LU.4": _check_tap_distance,
    "55_Latch-up_152.csv:16:LU.4": _check_tap_distance,
    "14_COMP33_1.csv:17:DF.6": _check_df6_and_contacted_pl3b,
    "13_Nwell31.csv:5:NW.2a": _check_nw2a,
}


def validate_marker_against_base(
    descriptor: pdk_pb2.Pdk, marker: pdk_pb2.MosMarker
) -> None:
    """Forward structural check: every layer/pair overridden by `marker` exists
    in `LayoutRules` and every overridden figure is at least the base figure."""
    base_layers = {layer.name: layer for layer in descriptor.layout.layers}
    base_rules = {(rule.layer, rule.other): rule for rule in descriptor.layout.rules}
    for ml in marker.layers:
        if ml.name not in base_layers:
            raise AssertionError(f"marker {marker.layer}: unknown layer {ml.name}")
        base = base_layers[ml.name]
        if ml.min_width_nm > 0 and ml.min_width_nm < base.min_width_nm:
            raise AssertionError(
                f"marker {marker.layer} {ml.name} min_width_nm "
                f"{ml.min_width_nm} < base {base.min_width_nm}"
            )
        if ml.min_space_nm > 0 and ml.min_space_nm < base.min_space_nm:
            raise AssertionError(
                f"marker {marker.layer} {ml.name} min_space_nm "
                f"{ml.min_space_nm} < base {base.min_space_nm}"
            )
    for r in marker.rules:
        if r.HasField("space_nm"):
            base_spaces = [
                base_rules[key].space_nm
                for key in {(r.layer, r.other), (r.other, r.layer)}
                if key in base_rules and base_rules[key].HasField("space_nm")
            ]
            if not base_spaces:
                raise AssertionError(
                    f"marker {marker.layer} space ({r.layer}, {r.other}) has no base rule"
                )
            base_max = max(base_spaces)
            if r.space_nm < base_max:
                raise AssertionError(
                    f"marker {marker.layer} space ({r.layer}, {r.other}) "
                    f"{r.space_nm} < base {base_max}"
                )
        for field in ("enclosure_nm", "extension_nm"):
            if r.HasField(field):
                base_rule = base_rules.get((r.layer, r.other))
                if base_rule is None or not base_rule.HasField(field):
                    raise AssertionError(
                        f"marker {marker.layer} {field} ({r.layer}, {r.other}) "
                        "has no base rule"
                    )
                if getattr(r, field) < getattr(base_rule, field):
                    raise AssertionError(
                        f"marker {marker.layer} {field} ({r.layer}, {r.other}) "
                        f"{getattr(r, field)} < base {getattr(base_rule, field)}"
                    )
    if (
        marker.uncontacted_nm > 0
        and marker.uncontacted_nm < descriptor.source_drain.uncontacted_nm
    ):
        raise AssertionError(
            f"marker {marker.layer} uncontacted_nm {marker.uncontacted_nm} "
            f"< base {descriptor.source_drain.uncontacted_nm}"
        )


def validate_gf180_dualgate_ledger(
    descriptor: pdk_pb2.Pdk,
    ledger: drc_rules_pb2.RuleLedger,
    *,
    in_marker: dict[str, tuple[FigureRef, ...]] = _GF180_IN_MARKER,
    held_elsewhere: dict[str, HeldChecker] = _GF180_HELD_ELSEWHERE,
    out_of_scope: dict[str, str] = _GF180_OUT_OF_SCOPE,
    own_rules: dict[str, tuple[FigureRef, ...]] = _GF180_MARKER_OWN_RULES,
) -> None:
    """Validate `descriptor`'s `dualgate` marker against `ledger` in both
    directions."""
    pdk = pdk_lib.Pdk(descriptor)
    tech = Tech(pdk)
    markers = {m.layer: m for m in descriptor.layout.mos_markers}
    if "dualgate" not in markers:
        raise AssertionError("descriptor lacks dualgate marker")
    dualgate = markers["dualgate"]

    # 0. Class binding, GDS mask (55/0), and DV.9 (`own_wells`).
    class_entries = {
        c.device_class: list(c.markers) for c in descriptor.layout.mos_classes
    }
    if class_entries.get("thick_oxide") != ["dualgate"]:
        raise AssertionError(
            "thick_oxide must map to ['dualgate'] in layout.mos_classes, got "
            f"{class_entries.get('thick_oxide')!r}"
        )
    if tech.of_class("thick_oxide").markers != ("dualgate",):
        raise AssertionError(
            "Tech.of_class('thick_oxide').markers must be ('dualgate',), got "
            f"{tech.of_class('thick_oxide').markers!r}"
        )
    dualgate_layer = next(
        layer for layer in descriptor.layout.layers if layer.name == "dualgate"
    )
    if (dualgate_layer.gds.layer, dualgate_layer.gds.datatype) != (55, 0):
        raise AssertionError(
            f"dualgate GDS must be 55/0, got "
            f"{dualgate_layer.gds.layer}/{dualgate_layer.gds.datatype}"
        )
    if not dualgate.own_wells:
        raise AssertionError("dualgate must set own_wells: true (DV.9)")

    # 1. Base comparison (every override exists in LayoutRules and >= base).
    validate_marker_against_base(descriptor, dualgate)

    by_key = {entry.key: entry for entry in ledger.rules}

    # 2. Disjointness of the three reverse-direction lists.
    sets = (set(in_marker), set(held_elsewhere), set(out_of_scope))
    if sets[0] & sets[1] or sets[0] & sets[2] or sets[1] & sets[2]:
        raise AssertionError("the three differing-rule lists must be disjoint")

    # 3. Every differing voltage-column rule in the ledger is classified.
    differing: dict[str, drc_rules_pb2.RuleEntry] = {}
    for entry in ledger.rules:
        if "|" not in entry.figure:
            continue
        cols = [c.strip() for c in entry.figure.split("|")]
        if cols[0] == cols[-1]:
            continue
        table = entry.key.split(":", 1)[0]
        if table in _GF180_VOLTAGE_TABLES:
            differing[entry.key] = entry
        else:
            needs_dualgate = any(
                layer.name.lower() == "dualgate"
                or (layer.layer, layer.datatype) == (55, 0)
                for layer in entry.needs.layers
            )
            if needs_dualgate:
                raise AssertionError(
                    f"unexpected Dualgate multi-column table for {entry.key}"
                )

    classified = sets[0] | sets[1] | sets[2]
    missing = sorted(set(differing) - classified)
    extra = sorted(classified - set(differing))
    if missing:
        raise AssertionError(f"differing 6 V ledger rules not in any list: {missing}")
    if extra:
        raise AssertionError(f"classified rules not differing in ledger: {extra}")

    # 4. Every marker figure matches the ledger's 6 V column figure, and every
    #    field written on `dualgate` is covered by `in_marker` or `own_rules`.
    covered_refs: set[FigureRef] = set()
    for key, refs in in_marker.items():
        expected_nm = _um_to_nm(_column_6v(differing[key].figure))
        for ref in refs:
            actual_nm = _read_marker_figure(descriptor, dualgate, ref)
            if actual_nm != expected_nm:
                raise AssertionError(
                    f"{key} ({ref}): marker has {actual_nm} nm, ledger 6 V asks "
                    f"{expected_nm} nm"
                )
            covered_refs.add(ref)
        # PL.3b also bounds contacted shared diffusion length.
        if key == "16_Poly2_42.csv:7:PL.3b":
            _check_df6_and_contacted_pl3b(pdk, tech, _column_6v(differing[key].figure))

    for key, refs in own_rules.items():
        if key not in by_key:
            raise AssertionError(f"missing marker rule {key} in ledger")
        expected_nm = _um_to_nm(by_key[key].figure)
        for ref in refs:
            actual_nm = _read_marker_figure(descriptor, dualgate, ref)
            if actual_nm != expected_nm:
                raise AssertionError(
                    f"{key} ({ref}): marker has {actual_nm} nm, ledger asks "
                    f"{expected_nm} nm"
                )
            covered_refs.add(ref)

    # Ensure no undocumented marker figure exists beyond the ledger-checked set.
    actual_refs: set[FigureRef] = {
        ("own_min_width",),
        ("own_min_space",),
        ("diffusion_enclosure_nm",),
        ("poly_enclosure_nm",),
    }
    if dualgate.uncontacted_nm > 0:
        actual_refs.add(("uncontacted_nm",))
    for out in dualgate.outside:
        if out.rule:
            actual_refs.add(("outside", out.layer))
    for ml in dualgate.layers:
        if ml.min_width_nm > 0:
            actual_refs.add(("layer_width", ml.name))
        if ml.min_space_nm > 0:
            actual_refs.add(("layer_space", ml.name))
    for r in dualgate.rules:
        if r.HasField("space_nm"):
            actual_refs.add(("rule_space", r.layer, r.other))
        if r.HasField("enclosure_nm"):
            actual_refs.add(("rule_enclosure", r.layer, r.other))
        if r.HasField("extension_nm"):
            actual_refs.add(("rule_extension", r.layer, r.other))
    uncited = sorted(actual_refs - covered_refs)
    if uncited:
        raise AssertionError(f"marker figures not linked to any ledger rule: {uncited}")

    # Verify descriptor citations (`outside.rule` and `marker.cites`) against
    # the ledger and `own_rules`.
    known_rule_ids = {entry.id for entry in ledger.rules if entry.id}
    expected_outside_rule: dict[str, str] = {}
    required_enclosure_cites: set[str] = set()
    for key, refs in own_rules.items():
        rule_id = by_key[key].id
        for ref in refs:
            if ref[0] == "outside":
                expected_outside_rule[ref[1]] = rule_id
            elif ref[0] in ("diffusion_enclosure_nm", "poly_enclosure_nm"):
                required_enclosure_cites.add(rule_id)
    for out in dualgate.outside:
        expected_rule = expected_outside_rule.get(out.layer, "")
        if out.rule != expected_rule:
            raise AssertionError(
                f"marker {dualgate.layer} outside {out.layer!r} cites "
                f"{out.rule!r}, expected {expected_rule!r}"
            )
    # Effective outside clearances for every contributor (including Ledare's
    # uncited DV.3-figure choices for poly and nwell) must match DV.3 via
    # `Tech.marker_space`, catching both lowered values and uncited GDS aliases
    # that would override the effective clearance.
    dv3_nm = _um_to_nm(by_key["15_Dualgate40_1.csv:5:DV.3"].figure)
    for target in ("diff", "tap", "poly", "nwell"):
        effective_nm = tech.marker_space("dualgate", target)
        if effective_nm != dv3_nm:
            raise AssertionError(
                f"marker {dualgate.layer} effective outside space to {target!r} "
                f"is {effective_nm} nm, expected DV.3's {dv3_nm} nm"
            )
    for out in dualgate.outside:
        if out.space_nm != dv3_nm:
            raise AssertionError(
                f"marker {dualgate.layer} outside {out.layer!r} is "
                f"{out.space_nm} nm, expected DV.3's {dv3_nm} nm"
            )
    seen_cites: set[str] = set()
    for cite in dualgate.cites:
        if cite not in known_rule_ids:
            raise AssertionError(
                f"marker {dualgate.layer} cites unknown ledger rule {cite!r}"
            )
        if cite in seen_cites:
            raise AssertionError(
                f"marker {dualgate.layer} cites rule {cite!r} more than once"
            )
        seen_cites.add(cite)
    missing_cites = sorted(required_enclosure_cites - seen_cites)
    if missing_cites:
        raise AssertionError(
            f"marker {dualgate.layer} cites is missing enclosure rule(s): "
            f"{missing_cites}"
        )

    # 5. Check every held-elsewhere invariant.
    for key, checker in held_elsewhere.items():
        checker(pdk, tech, _column_6v(differing[key].figure))


class MosMarkersLedgerTest(unittest.TestCase):
    """Both-direction validation of MOSFET marker figures against DRC ledgers."""

    def setUp(self) -> None:
        self.ledger = _load_gf180_ledger()

    def test_shipped_descriptors_markers_hold_against_base(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            descriptor = pdk_testing.load(name).descriptor
            for marker in descriptor.layout.mos_markers:
                validate_marker_against_base(descriptor, marker)
                if name == "gf180mcuD" and marker.layer == "dualgate":
                    validate_gf180_dualgate_ledger(descriptor, self.ledger)

    def test_gf180_dualgate_fixture_matches_ledger_both_ways(self) -> None:
        validate_gf180_dualgate_ledger(_gf180_dualgate_fixture(), self.ledger)

    def test_omitted_differing_6v_rule_fails(self) -> None:
        fixture = _gf180_dualgate_fixture()
        dropped = dict(_GF180_OUT_OF_SCOPE)
        dropped.pop("16_Poly2_42.csv:12:PL.7")
        with self.assertRaisesRegex(AssertionError, "PL.7"):
            validate_gf180_dualgate_ledger(fixture, self.ledger, out_of_scope=dropped)

        # Adding a brand-new differing 6 V rule to the ledger also fails.
        extended = drc_rules_pb2.RuleLedger()
        extended.CopyFrom(self.ledger)
        extra = extended.rules.add()
        extra.key = "14_COMP33_1.csv:99:DF.99"
        extra.id = "DF.99"
        extra.figure = "0.2 | 0.5"
        with self.assertRaisesRegex(AssertionError, "DF.99"):
            validate_gf180_dualgate_ledger(fixture, extended)

    def test_broken_held_elsewhere_invariants_fail(self) -> None:
        # 1. Drawn end region falling below DF.6's 400 nm fails.
        short_end = _gf180_dualgate_fixture()
        short_end.layout.mos.contact_to_gate_nm = 50
        with self.assertRaisesRegex(AssertionError, "DF.6"):
            validate_gf180_dualgate_ledger(short_end, self.ledger)

        # 2. thick_oxide min_length_nm disagreeing with PL.2 fails.
        short_gate = _gf180_dualgate_fixture()
        thick = next(dc for dc in short_gate.device_classes if dc.name == "thick_oxide")
        thick.nmos.min_length_nm = 600
        with self.assertRaisesRegex(AssertionError, "PL.2"):
            validate_gf180_dualgate_ledger(short_gate, self.ledger)

        # 3. thick_oxide tap_distance exceeding DF.13/LU.3's 15 um fails.
        far_tap = _gf180_dualgate_fixture()
        for rule in far_tap.signoff.tap_distance.limits.rules:
            if rule.device_class == "thick_oxide":
                for step in rule.steps:
                    step.distance_nm = 20_000
        with self.assertRaisesRegex(AssertionError, "tap_distance"):
            validate_gf180_dualgate_ledger(far_tap, self.ledger)

        # 4. thick_oxide nwell space below NW.2a fails (and NW.2b fails too).
        narrow_well = _gf180_dualgate_fixture()
        narrow_well.layout.mos_markers[0].layers[3].min_space_nm = 700
        with self.assertRaisesRegex(AssertionError, "min_space_nm"):
            validate_gf180_dualgate_ledger(narrow_well, self.ledger)

    def test_mismatched_or_below_base_marker_figure_fails(self) -> None:
        below_base = _gf180_dualgate_fixture()
        below_base.layout.mos_markers[0].layers[0].min_width_nm = 200
        with self.assertRaisesRegex(AssertionError, "< base"):
            validate_gf180_dualgate_ledger(below_base, self.ledger)

        wrong_6v = _gf180_dualgate_fixture()
        wrong_6v.layout.mos_markers[0].rules[0].space_nm = 280
        with self.assertRaisesRegex(AssertionError, "PL.5a"):
            validate_gf180_dualgate_ledger(wrong_6v, self.ledger)

        # Lowering a reverse base spelling (`diff`–`poly` at 350 nm vs marker's
        # `poly`–`diff` at 300 nm) must also fail.
        reverse_base = _gf180_dualgate_fixture()
        rev = reverse_base.layout.rules.add()
        rev.layer = "diff"
        rev.other = "poly"
        rev.space_nm = 350
        with self.assertRaisesRegex(AssertionError, "< base"):
            validate_gf180_dualgate_ledger(reverse_base, self.ledger)

    def test_wrong_or_unknown_marker_citations_fail(self) -> None:
        # Wrong outside-space rule citation (DV.8 instead of DV.3).
        wrong_outside_rule = _gf180_dualgate_fixture()
        wrong_outside_rule.layout.mos_markers[0].outside[0].rule = "DV.8"
        with self.assertRaisesRegex(AssertionError, "DV.8"):
            validate_gf180_dualgate_ledger(wrong_outside_rule, self.ledger)

        # Unexpected rule citation on a Ledare-choice outside space (poly).
        extra_outside_rule = _gf180_dualgate_fixture()
        extra_outside_rule.layout.mos_markers[0].outside[2].rule = "DV.3"
        with self.assertRaisesRegex(AssertionError, r"outside.*poly"):
            validate_gf180_dualgate_ledger(extra_outside_rule, self.ledger)

        # Unknown rule ID in `marker.cites`.
        unknown_cite = _gf180_dualgate_fixture()
        unknown_cite.layout.mos_markers[0].cites[0] = "NO.SUCH.RULE"
        with self.assertRaisesRegex(AssertionError, "unknown ledger rule"):
            validate_gf180_dualgate_ledger(unknown_cite, self.ledger)

        # Missing required enclosure rule (DV.6) in `marker.cites`.
        missing_cite = _gf180_dualgate_fixture()
        del missing_cite.layout.mos_markers[0].cites[0]
        with self.assertRaisesRegex(AssertionError, "DV.6"):
            validate_gf180_dualgate_ledger(missing_cite, self.ledger)

        # Lowering Ledare's uncited outside clearances for poly or nwell fails.
        for idx, target in ((2, "poly"), (3, "nwell")):
            low_outside = _gf180_dualgate_fixture()
            low_outside.layout.mos_markers[0].outside[idx].space_nm = 1
            with self.assertRaisesRegex(AssertionError, target):
                validate_gf180_dualgate_ledger(low_outside, self.ledger)

        # Adding an uncited GDS alias (`resistor` on Poly2 30/0) at 999 nm
        # raises the effective poly clearance and must fail.
        alias_override = _gf180_dualgate_fixture()
        alias = alias_override.layout.mos_markers[0].outside.add()
        alias.layer = "resistor"
        alias.space_nm = 999
        with self.assertRaisesRegex(AssertionError, "poly"):
            validate_gf180_dualgate_ledger(alias_override, self.ledger)

    def test_wrong_class_binding_gds_or_own_wells_fails(self) -> None:
        # Redirecting thick_oxide to a different marker fails.
        redirected = _gf180_dualgate_fixture()
        other_layer = redirected.layout.layers.add()
        other_layer.name = "other_dg"
        other_layer.gds.layer = 56
        other_layer.gds.datatype = 0
        other_layer.min_width_nm = 700
        other_layer.min_space_nm = 440
        other_marker = redirected.layout.mos_markers.add()
        other_marker.layer = "other_dg"
        for target in ("diff", "tap", "poly", "nwell"):
            out = other_marker.outside.add()
            out.layer = target
            out.space_nm = 240
        thick_entry = next(
            c for c in redirected.layout.mos_classes if c.device_class == "thick_oxide"
        )
        thick_entry.markers[:] = ["other_dg"]
        with self.assertRaisesRegex(AssertionError, "thick_oxide"):
            validate_gf180_dualgate_ledger(redirected, self.ledger)

        # Moving dualgate off GDS 55/0 fails.
        wrong_gds = _gf180_dualgate_fixture()
        dg_layer = next(
            layer for layer in wrong_gds.layout.layers if layer.name == "dualgate"
        )
        dg_layer.gds.layer = 56
        with self.assertRaisesRegex(AssertionError, "55/0"):
            validate_gf180_dualgate_ledger(wrong_gds, self.ledger)

        # Disabling own_wells (DV.9) fails.
        no_own_wells = _gf180_dualgate_fixture()
        no_own_wells.layout.mos_markers[0].own_wells = False
        with self.assertRaisesRegex(AssertionError, "own_wells"):
            validate_gf180_dualgate_ledger(no_own_wells, self.ledger)


if __name__ == "__main__":
    unittest.main()
