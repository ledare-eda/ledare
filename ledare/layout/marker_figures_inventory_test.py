# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Inventory of layout modules that read figures a MOSFET marker can change
(docs/proposals/done/mosfet_classes.md, "A class's rules are a view").

Per PDK (both the shipped descriptors and an in-memory Dualgate fixture, plus a
synthetic marker covering every admitted field), this test lists every figure
that any `MosMarker` changes and scans every non-test Rust source of the layout
crates (collected hermetically via `layout_rust_sources`) for reads of those
figures. Every module that reads a marker-changeable figure (directly by
literal or through a dynamic layer lookup) must be registered in `INVENTORY`
with the view it takes; any new unlisted reader fails the test so it cannot
silently read base rules instead of the class's view.
"""

from __future__ import annotations

import os
import re
import unittest
from pathlib import Path
from typing import NamedTuple

from ledare.layout.mos_markers_fixture import (
    gf180_dualgate_fixture as _gf180_dualgate_fixture,
)
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing

# The layers that a MOSFET marker stands over and may adjust.
_CONTRIBUTORS: frozenset[str] = frozenset({"diff", "tap", "poly", "nwell"})
_ADMITTED_WIDTH: frozenset[str] = frozenset({"diff", "tap", "poly"})
_ADMITTED_SPACE: frozenset[str] = frozenset({"diff", "tap", "poly", "nwell"})
_ADMITTED_SPACE_PAIRS: frozenset[tuple[str, str]] = frozenset(
    {
        ("diff", "tap"),
        ("diff", "poly"),
        ("poly", "tap"),
        ("diff", "nwell"),
        ("nwell", "tap"),
    }
)
_ADMITTED_ENCLOSURES: frozenset[tuple[str, str]] = frozenset(
    {("nwell", "diff"), ("nwell", "tap")}
)
_ADMITTED_EXTENSIONS: frozenset[tuple[str, str]] = frozenset({("poly", "diff")})

# A marker-changeable figure, represented as a tagged tuple:
#   ("layer_width", layer)
#   ("layer_space", layer)
#   ("pair_space", layer_a, layer_b)   # canonical sorted order
#   ("enclosure", layer, other)        # directed
#   ("extension", layer, other)        # directed
#   ("uncontacted_nm",)
Figure = tuple[str, ...]

# A source-level read found by static scanning: either an exact `Figure` or a
# dynamic lookup whose kind matches a class of figures:
#   ("dynamic_width",)
#   ("dynamic_space",)
#   ("dynamic_pair_space", known_layer_or_star)
#   ("dynamic_enclosure", a_or_star, b_or_star)
#   ("dynamic_extension", a_or_star, b_or_star)
#   ("dynamic_layer_dim",)
ReadKind = tuple[str, ...]


class InventoryEntry(NamedTuple):
    """One module's declared view and allowed figure-read patterns."""

    view: str
    reads: frozenset[ReadKind]


# Modules implementing `Tech` itself (not consumers of views).
_TECH_IMPLEMENTATION: frozenset[str] = frozenset(
    {
        "ledare/layout/model/tech.rs",
        "ledare/layout/core_extension.rs",
    }
)

# Every layout Rust module allowed to read a marker-changeable figure, stating
# which view it takes (`docs/proposals/done/mosfet_classes.md`, "Which code takes
# which view") and the exact read patterns it performs.
INVENTORY: dict[str, InventoryEntry] = {
    # --- Row construction & primitives ---
    "ledare/layout/devices/mos.rs": InventoryEntry(
        view="row's class view",
        reads=frozenset(
            {
                ("dynamic_enclosure", "*", "*"),
                ("dynamic_space",),
                ("dynamic_width",),
                ("extension", "poly", "diff"),
                ("layer_space", "diff"),
                ("layer_space", "poly"),
                ("layer_width", "diff"),
                ("layer_width", "poly"),
                ("layer_width", "tap"),
                ("pair_space", "diff", "poly"),
                ("pair_space", "poly", "tap"),
                ("uncontacted_nm",),
            }
        ),
    ),
    "ledare/layout/devices/passives.rs": InventoryEntry(
        view="base view (passive rows stand outside marker frames)",
        reads=frozenset(
            {
                ("dynamic_enclosure", "*", "*"),
                ("dynamic_enclosure", "*", "diff"),
                ("dynamic_enclosure", "*", "tap"),
                ("dynamic_layer_dim",),
                ("dynamic_space",),
                ("layer_space", "tap"),
                ("layer_width", "tap"),
                ("pair_space", "diff", "tap"),
            }
        ),
    ),
    "ledare/layout/devices/primitives.rs": InventoryEntry(
        view="caller's view (cut/conductor width & enclosure helper)",
        reads=frozenset(
            {
                ("dynamic_enclosure", "*", "*"),
                ("dynamic_width",),
            }
        ),
    ),
    # --- Placed-row checks & finishing ---
    "ledare/layout/draw/applied.rs": InventoryEntry(
        view="base view (reads metal pin layer min_width_nm only)",
        reads=frozenset({("dynamic_layer_dim",)}),
    ),
    "ledare/layout/draw/authored_interface.rs": InventoryEntry(
        view="base view (reads metal continuation/mating strip min_width_nm only)",
        reads=frozenset({("dynamic_width",)}),
    ),
    "ledare/layout/draw/check_placed_rows.rs": InventoryEntry(
        view="class of each stated row's first transistor, read row by row "
        "(`techniques::unmarked_sharing`)",
        reads=frozenset(
            {
                ("layer_width", "poly"),
                ("pair_space", "diff", "poly"),
            }
        ),
    ),
    "ledare/layout/draw/finishing_relaxed/given.rs": InventoryEntry(
        view="base view (metal relaxed spaces only)",
        reads=frozenset({("dynamic_space",)}),
    ),
    "ledare/layout/draw/finishing_checks.rs": InventoryEntry(
        view="base view (fill exclusion layer min_space_nm only)",
        reads=frozenset({("dynamic_layer_dim",)}),
    ),
    "ledare/layout/draw/finishing_records/native_shapes.rs": InventoryEntry(
        view="base view (interconnect conductors/cuts only; native via-pad classification)",
        reads=frozenset({("dynamic_enclosure", "*", "*"), ("dynamic_width",)}),
    ),
    "ledare/layout/draw/finishing_techniques.rs": InventoryEntry(
        view="class of each stated row's first transistor, read row by row "
        "(`techniques::unmarked_sharing`)",
        reads=frozenset(
            {
                ("layer_width", "poly"),
                ("pair_space", "diff", "poly"),
            }
        ),
    ),
    "ledare/layout/finish/connectivity.rs": InventoryEntry(
        view="base view (conductor/cut spacing; no marker changes these)",
        reads=frozenset({("dynamic_layer_dim",), ("dynamic_space",)}),
    ),
    "ledare/layout/finish/relaxed_caps.rs": InventoryEntry(
        view="view under markers covering the gate shape (G13 end caps)",
        reads=frozenset(
            {
                ("dynamic_pair_space", "poly"),
                ("dynamic_space",),
                ("extension", "poly", "diff"),
                ("layer_space", "poly"),
                ("pair_space", "diff", "poly"),
            }
        ),
    ),
    "ledare/layout/finish/relaxed_fill.rs": InventoryEntry(
        view="view under markers covering the shape (poly_blocked) / base for metals",
        reads=frozenset(
            {
                ("dynamic_pair_space", "poly"),
                ("dynamic_space",),
                ("dynamic_width",),
            }
        ),
    ),
    "ledare/layout/finish/relaxed_room.rs": InventoryEntry(
        view="view under markers covering the shape (non-metal) / base for metals",
        reads=frozenset({("dynamic_space",)}),
    ),
    "ledare/layout/finish/relaxed_widths.rs": InventoryEntry(
        view="base view (metal relaxed widths only)",
        reads=frozenset({("dynamic_space",), ("dynamic_width",)}),
    ),
    "ledare/layout/finish/stated_metal.rs": InventoryEntry(
        view="base view (metals/cuts only)",
        reads=frozenset({("dynamic_enclosure", "*", "*"), ("dynamic_width",)}),
    ),
    # --- Shared model helpers ---
    "ledare/layout/model/end_pads.rs": InventoryEntry(
        view="base view (metal/cut end pads only)",
        reads=frozenset({("dynamic_width",)}),
    ),
    "ledare/layout/model/margins.rs": InventoryEntry(
        view="caller's view (cell margin spacing helper)",
        reads=frozenset({("dynamic_space",)}),
    ),
    "ledare/layout/model/physical_interface.rs": InventoryEntry(
        view="base view (reads metal site/continuation layer min_width_nm only)",
        reads=frozenset({("dynamic_layer_dim",)}),
    ),
    "ledare/layout/model/spacing.rs": InventoryEntry(
        view="caller's view (generic layer_space helper)",
        reads=frozenset(
            {
                ("dynamic_layer_dim",),
                ("dynamic_pair_space", "*"),
                ("dynamic_space",),
            }
        ),
    ),
    # --- Procedural scripts ---
    "ledare/layout/procedural/rules.rs": InventoryEntry(
        view="base view (procedural script rules() API)",
        reads=frozenset(
            {
                ("dynamic_enclosure", "*", "*"),
                ("dynamic_pair_space", "*"),
                ("dynamic_width",),
            }
        ),
    ),
    # --- Routing lowering ---
    "ledare/layout/routing/lowering/passes/graph_footprints/drawable.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset(
            {
                ("dynamic_enclosure", "*", "*"),
                ("dynamic_layer_dim",),
                ("dynamic_pair_space", "*"),
                ("dynamic_width",),
            }
        ),
    ),
    "ledare/layout/routing/lowering/passes/graph_footprints/end_rooms.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_width",)}),
    ),
    "ledare/layout/routing/lowering/passes/graph_footprints/orders.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_space",)}),
    ),
    "ledare/layout/routing/lowering/passes/graph_rows.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_space",), ("dynamic_width",)}),
    ),
    "ledare/layout/routing/lowering/passes/open_orders.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_space",), ("dynamic_width",)}),
    ),
    "ledare/layout/routing/lowering/passes/proofs/checked.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_width",)}),
    ),
    "ledare/layout/routing/lowering/passes/proofs/conductor.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_layer_dim",)}),
    ),
    "ledare/layout/routing/lowering/passes/proofs/declared.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_space",)}),
    ),
    "ledare/layout/routing/lowering/passes/proofs/facing.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_space",)}),
    ),
    "ledare/layout/routing/lowering/passes/proofs/merged_metal.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_space",), ("dynamic_width",)}),
    ),
    "ledare/layout/routing/lowering/passes/proofs/separation.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_space",)}),
    ),
    "ledare/layout/routing/lowering/passes/row_places.rs": InventoryEntry(
        view="largest of every distinct view of either frame's shapes, the base "
        "among them where a shape stands under no marker (within_reach / seam "
        "lookup)",
        reads=frozenset({("dynamic_space",)}),
    ),
    "ledare/layout/routing/lowering/passes/sides.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_space",), ("dynamic_width",)}),
    ),
    "ledare/layout/routing/lowering/passes/via_rows/end_rooms.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_width",)}),
    ),
    "ledare/layout/routing/lowering/passes/widths.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_width",)}),
    ),
    "ledare/layout/routing/lowering/program/realization.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_space",), ("dynamic_width",)}),
    ),
    "ledare/layout/routing/lowering/program/site_orders.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_space",), ("dynamic_width",)}),
    ),
    "ledare/layout/routing/lowering/rules/cuts.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset(
            {
                ("dynamic_enclosure", "*", "*"),
                ("dynamic_space",),
                ("dynamic_width",),
            }
        ),
    ),
    "ledare/layout/routing/lowering/rules/spacings.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_space",)}),
    ),
    "ledare/layout/routing/lowering/values/placing.rs": InventoryEntry(
        view="base view (routing metals/cuts only)",
        reads=frozenset({("dynamic_width",)}),
    ),
    # --- Rows placement, stacking, facing, seams, rings, uncontacted ---
    "ledare/layout/rows/cell_rules.rs": InventoryEntry(
        view="larger of base view and views of markers present at the seam",
        reads=frozenset(
            {
                ("dynamic_layer_dim",),
                ("dynamic_pair_space", "*"),
                ("dynamic_space",),
            }
        ),
    ),
    "ledare/layout/rows/facing.rs": InventoryEntry(
        view="larger of the two facing shapes' own views, each by its kind: "
        "its row's markers, its connected well's or its ring's rows "
        "(`Rows.viewed`), or the base (shared lookup with within_reach)",
        reads=frozenset({("dynamic_space",)}),
    ),
    "ledare/layout/rows/instances.rs": InventoryEntry(
        view="seam lookup (cells beside cells)",
        reads=frozenset({("dynamic_layer_dim",), ("dynamic_space",)}),
    ),
    "ledare/layout/rows/native/marker_bands.rs": InventoryEntry(
        view="the frame's class view / marker band cap growth & min_width_nm",
        reads=frozenset({("dynamic_layer_dim",), ("extension", "poly", "diff")}),
    ),
    "ledare/layout/rows/native/meets.rs": InventoryEntry(
        view="the frame's class view (a met pin's metal's min_width_nm) / seam "
        "lookup (rows of cells that meet)",
        reads=frozenset({("dynamic_layer_dim",), ("dynamic_space",)}),
    ),
    "ledare/layout/rows/native/mixed.rs": InventoryEntry(
        view="each connected well's figures, the largest of its rows' views, "
        "else the base",
        reads=frozenset({("enclosure", "nwell", "tap")}),
    ),
    "ledare/layout/rows/native/transistor_rows.rs": InventoryEntry(
        view="each row's view, under its markers (the frame's class view in a "
        "frame of one class)",
        reads=frozenset({("dynamic_space",)}),
    ),
    "ledare/layout/rows/rings.rs": InventoryEntry(
        view="the ring's class view; the n-well's figures between a column "
        "and the rows beside it at its connected well's",
        reads=frozenset(
            {
                ("dynamic_enclosure", "*", "diff"),
                ("dynamic_enclosure", "*", "tap"),
                ("dynamic_enclosure", "nwell", "*"),
                ("dynamic_pair_space", "nwell"),
            }
        ),
    ),
    "ledare/layout/rows/runs.rs": InventoryEntry(
        view="each row's view; each connected well's figures, the largest of "
        "its rows' views; a band's marker's enclosures and spaces; a poly "
        "contributor's cap growth by its row's view",
        reads=frozenset(
            {
                ("dynamic_enclosure", "nwell", "*"),
                ("dynamic_layer_dim",),
                ("extension", "poly", "diff"),
            }
        ),
    ),
    "ledare/layout/rows/seams.rs": InventoryEntry(
        view="larger of base view and views of markers present at the seam",
        reads=frozenset({("dynamic_space",)}),
    ),
    "ledare/layout/rows/stacking.rs": InventoryEntry(
        view="each row's view, the larger of two neighbours' for a rule between "
        "them; each connected well's figures, the largest of its rows' views "
        "(the frame's class view in a frame of one class)",
        reads=frozenset(
            {
                ("dynamic_enclosure", "*", "*"),
                ("dynamic_enclosure", "*", "tap"),
                ("dynamic_enclosure", "nwell", "*"),
                ("dynamic_layer_dim",),
                ("dynamic_pair_space", "*"),
                ("dynamic_pair_space", "nwell"),
                ("dynamic_space",),
                ("enclosure", "nwell", "tap"),
                ("layer_space", "nwell"),
            }
        ),
    ),
    "ledare/layout/rows/uncontacted.rs": InventoryEntry(
        view="row's class view (`tech.uncontacted_nm()`)",
        reads=frozenset({("uncontacted_nm",)}),
    ),
    "ledare/layout/rows/units.rs": InventoryEntry(
        view="base view (capacitor units: metals/plates only)",
        reads=frozenset({("dynamic_enclosure", "*", "*"), ("dynamic_width",)}),
    ),
    "ledare/layout/rows/window.rs": InventoryEntry(
        view="base view (metal strap width only)",
        reads=frozenset({("dynamic_width",)}),
    ),
    "ledare/layout/statements/statements.rs": InventoryEntry(
        view="base view (metal statements only)",
        reads=frozenset({("dynamic_space",), ("dynamic_width",)}),
    ),
    "ledare/layout/stick/frontend/facts.rs": InventoryEntry(
        view="base view (stick frontend layer/cut facts for routing & statements)",
        reads=frozenset({("dynamic_layer_dim",)}),
    ),
}

_TECH_METHODS = (
    r"width|space|rule_space|drawn_space|relaxed_space"
    r"|enclosure|extension|relaxed_end_cap|layer"
)

_CALL_RE = re.compile(
    rf"(?:(?<!\.)\.\s*({_TECH_METHODS})\s*\("
    rf"|\bTech\s*::\s*({_TECH_METHODS}|uncontacted_nm)\s*\("
    rf"|\b(spacing::layer_space|layer_space|spacing::shapes_space|shapes_space"
    rf"|seams::space|cell_rules::space)\s*\("
    rf"|\.\s*(uncontacted_nm)\b)"
)


def marker_changed_figures(descriptor: pdk_pb2.Pdk) -> set[Figure]:
    """Every layout figure changed by any `MosMarker` in `descriptor`."""
    changed: set[Figure] = set()
    for marker in descriptor.layout.mos_markers:
        for ml in marker.layers:
            if ml.min_width_nm > 0:
                changed.add(("layer_width", ml.name))
            if ml.min_space_nm > 0:
                changed.add(("layer_space", ml.name))
        for r in marker.rules:
            if r.HasField("space_nm"):
                a, b = sorted((r.layer, r.other))
                changed.add(("pair_space", a, b))
            if r.HasField("enclosure_nm"):
                changed.add(("enclosure", r.layer, r.other))
            if r.HasField("extension_nm"):
                changed.add(("extension", r.layer, r.other))
        if marker.uncontacted_nm > 0:
            changed.add(("uncontacted_nm",))
    return changed


def _strip_rust_comments(source: str) -> str:
    source = re.sub(r"//[^\n]*", "", source)
    return re.sub(r"/\*.*?\*/", "", source, flags=re.S)


def _extract_paren(text: str, open_idx: int) -> str:
    depth = 1
    i = open_idx
    in_str = False
    esc = False
    while i < len(text) and depth > 0:
        ch = text[i]
        if in_str:
            if esc:
                esc = False
            elif ch == "\\":
                esc = True
            elif ch == '"':
                in_str = False
        else:
            if ch == '"':
                in_str = True
            elif ch == "(":
                depth += 1
            elif ch == ")":
                depth -= 1
        i += 1
    return text[open_idx : i - 1]


def _split_args(arg_str: str) -> list[str]:
    args: list[str] = []
    depth = 0
    cur: list[str] = []
    in_str = False
    esc = False
    for ch in arg_str:
        if in_str:
            cur.append(ch)
            if esc:
                esc = False
            elif ch == "\\":
                esc = True
            elif ch == '"':
                in_str = False
            continue
        if ch == '"':
            in_str = True
            cur.append(ch)
        elif ch in "([{":
            depth += 1
            cur.append(ch)
        elif ch in ")]}":
            depth -= 1
            cur.append(ch)
        elif ch == "," and depth == 0:
            args.append("".join(cur).strip())
            cur = []
        else:
            cur.append(ch)
    tail = "".join(cur).strip()
    if tail:
        args.append(tail)
    return args


def _string_literal(expr: str) -> str | None:
    stripped = expr.strip()
    for pattern in (r'"([^"]+)"', r'Some\(\s*"([^"]+)"\s*\)'):
        m = re.fullmatch(pattern, stripped)
        if m is not None:
            return m.group(1)
    return None


def scan_rust_reads(source: str) -> set[ReadKind]:
    """Scan Rust `source` for every read of a marker-changeable figure."""
    text = _strip_rust_comments(source)
    has_min_width = bool(re.search(r"\bmin_width_nm\b", text))
    has_min_space = bool(re.search(r"\bmin_space_nm\b", text))
    reads: set[ReadKind] = set()
    if re.search(r"(?<!\.)\.\s*rules\b(?!\s*\()", text):
        if re.search(r"\bspace_nm\b", text):
            reads.add(("dynamic_pair_space", "*"))
        if re.search(r"\benclosure_nm\b", text):
            reads.add(("dynamic_enclosure", "*", "*"))
        if re.search(r"\bextension_nm\b", text):
            reads.add(("dynamic_extension", "*", "*"))
    if re.search(r"(?<!\.)\.\s*layers\b(?!\s*\()", text) and (
        has_min_width or has_min_space
    ):
        reads.add(("dynamic_layer_dim",))
    for match in _CALL_RE.finditer(text):
        if match.group(4) == "uncontacted_nm":
            reads.add(("uncontacted_nm",))
            continue
        method = match.group(1)
        assoc_method = match.group(2)
        helper_fn = match.group(3)
        raw_args = _extract_paren(text, match.end())
        args = _split_args(raw_args)
        if helper_fn is not None:
            reads.add(("dynamic_space",))
            continue
        if assoc_method is not None:
            if assoc_method == "uncontacted_nm":
                reads.add(("uncontacted_nm",))
                continue
            method = assoc_method
            args = args[1:]
        if method == "relaxed_end_cap":
            reads.add(("extension", "poly", "diff"))
        elif method == "width":
            if len(args) == 1:
                layer = _string_literal(args[0])
                if layer is None:
                    reads.add(("dynamic_width",))
                elif layer in _ADMITTED_WIDTH:
                    reads.add(("layer_width", layer))
        elif method in ("space", "drawn_space", "relaxed_space"):
            if len(args) >= 2:
                a = _string_literal(args[0])
                if args[1].strip() == "None":
                    if a is None:
                        reads.add(("dynamic_space",))
                    elif a in _ADMITTED_SPACE:
                        reads.add(("layer_space", a))
                else:
                    b = _string_literal(args[1])
                    if a is None or b is None:
                        known = a or b
                        if known is None or known in _CONTRIBUTORS:
                            reads.add(("dynamic_pair_space", known or "*"))
                    else:
                        pair = (min(a, b), max(a, b))
                        if a == b and a in _ADMITTED_SPACE:
                            reads.add(("layer_space", a))
                        elif pair in _ADMITTED_SPACE_PAIRS:
                            reads.add(("pair_space", pair[0], pair[1]))
        elif method == "rule_space":
            if len(args) == 2:
                a, b = _string_literal(args[0]), _string_literal(args[1])
                if a is None or b is None:
                    known = a or b
                    if known is None or known in _CONTRIBUTORS:
                        reads.add(("dynamic_pair_space", known or "*"))
                else:
                    pair = (min(a, b), max(a, b))
                    if pair in _ADMITTED_SPACE_PAIRS:
                        reads.add(("pair_space", pair[0], pair[1]))
        elif method == "enclosure":
            if len(args) == 2:
                a, b = _string_literal(args[0]), _string_literal(args[1])
                if a is None or b is None:
                    if (a is None or a == "nwell") and (
                        b is None or b in ("diff", "tap")
                    ):
                        reads.add(("dynamic_enclosure", a or "*", b or "*"))
                elif (a, b) in _ADMITTED_ENCLOSURES:
                    reads.add(("enclosure", a, b))
        elif method == "extension":
            if len(args) == 2:
                a, b = _string_literal(args[0]), _string_literal(args[1])
                if a is None or b is None:
                    if (a is None or a == "poly") and (b is None or b == "diff"):
                        reads.add(("dynamic_extension", a or "*", b or "*"))
                elif (a, b) in _ADMITTED_EXTENSIONS:
                    reads.add(("extension", a, b))
        elif method == "layer":
            if len(args) == 1 and (has_min_width or has_min_space):
                layer = _string_literal(args[0])
                if layer is None:
                    reads.add(("dynamic_layer_dim",))
                elif layer in _CONTRIBUTORS:
                    if has_min_width and layer in _ADMITTED_WIDTH:
                        reads.add(("layer_width", layer))
                    if has_min_space and layer in _ADMITTED_SPACE:
                        reads.add(("layer_space", layer))
    return reads


def read_matches_figure(read: ReadKind, figure: Figure) -> bool:
    """Whether static `read` can read `figure`."""
    if read == figure:
        return True
    kind = read[0]
    fkind = figure[0]
    if kind == "dynamic_width":
        return fkind == "layer_width"
    if kind == "dynamic_space":
        return fkind in ("layer_space", "pair_space")
    if kind == "dynamic_layer_dim":
        return fkind in ("layer_width", "layer_space")
    if kind == "dynamic_pair_space":
        if fkind != "pair_space":
            return False
        known = read[1]
        return known == "*" or known in (figure[1], figure[2])
    if kind == "dynamic_enclosure":
        if fkind != "enclosure":
            return False
        return read[1] in ("*", figure[1]) and read[2] in ("*", figure[2])
    if kind == "dynamic_extension":
        if fkind != "extension":
            return False
        return read[1] in ("*", figure[1]) and read[2] in ("*", figure[2])
    return False


def _is_test_source(rel: str) -> bool:
    name = Path(rel).name
    parts = Path(rel).parts
    return (
        name.endswith("_tests.rs")
        or name.endswith("_test.rs")
        or name in ("tests.rs", "testing.rs")
        or "testing" in parts
        or "cases" in parts
        or "lowering_cases" in parts
    )


def _layout_rust_sources() -> dict[str, str]:
    """Read every non-test Rust source file under `ledare/layout/` from the
    hermetic `layout_rust_sources` runfiles tree."""
    root = Path(os.environ["TEST_SRCDIR"]) / os.environ["TEST_WORKSPACE"]
    layout_dir = root / "ledare" / "layout"
    sources: dict[str, str] = {}
    for path in sorted(layout_dir.rglob("*.rs")):
        rel = path.relative_to(root).as_posix()
        if rel in _TECH_IMPLEMENTATION or _is_test_source(rel):
            continue
        sources[rel] = path.read_text()
    return sources


def check_inventory(
    sources: dict[str, str],
    changed_figures: set[Figure],
    inventory: dict[str, InventoryEntry] = INVENTORY,
    *,
    check_stale: bool = True,
) -> list[str]:
    """Return every inventory violation for `sources` against `changed_figures`."""
    problems: list[str] = []
    for rel, text in sorted(sources.items()):
        reads = scan_rust_reads(text)
        affected = {
            r
            for r in reads
            if any(read_matches_figure(r, fig) for fig in changed_figures)
        }
        if not affected:
            continue
        entry = inventory.get(rel)
        if entry is None:
            problems.append(
                f"unlisted module {rel} reads marker-changeable figure(s): "
                f"{sorted(affected)}"
            )
            continue
        unexpected = sorted(affected - entry.reads)
        if unexpected:
            problems.append(
                f"module {rel} reads undeclared marker-changeable figure(s): "
                f"{unexpected}"
            )
    if check_stale:
        for rel, entry in sorted(inventory.items()):
            if rel not in sources:
                problems.append(f"stale inventory entry (file missing): {rel}")
                continue
            actual = scan_rust_reads(sources[rel])
            unused = sorted(entry.reads - actual)
            if unused:
                problems.append(
                    f"stale inventory entry for {rel}: unused reads {unused}"
                )
    return problems


def _all_admitted_figures() -> set[Figure]:
    """Every figure that any valid `MosMarker` may change."""
    figures: set[Figure] = {("uncontacted_nm",)}
    for layer in _ADMITTED_WIDTH:
        figures.add(("layer_width", layer))
    for layer in _ADMITTED_SPACE:
        figures.add(("layer_space", layer))
    for a, b in _ADMITTED_SPACE_PAIRS:
        figures.add(("pair_space", min(a, b), max(a, b)))
    for a, b in _ADMITTED_ENCLOSURES:
        figures.add(("enclosure", a, b))
    for a, b in _ADMITTED_EXTENSIONS:
        figures.add(("extension", a, b))
    return figures


class MarkerFiguresInventoryTest(unittest.TestCase):
    """Holds the inventory of layout modules reading marker-changeable figures."""

    def test_inventory_covers_all_layout_modules_for_pdks_and_fixture(self) -> None:
        sources = _layout_rust_sources()
        self.assertGreater(len(sources), 40)

        # Shipped PDKs (0 changed figures in step 1; populated automatically in step 4).
        for name in ("gf180mcuD", "sky130A"):
            changed = marker_changed_figures(pdk_testing.load(name).descriptor)
            with self.subTest(pdk=name):
                self.assertEqual(
                    check_inventory(sources, changed, check_stale=False), []
                )

        # Dualgate fixture builds a valid Tech view and matches the ledger fixture.
        dualgate_descriptor = _gf180_dualgate_fixture()
        Tech(pdk_lib.Pdk(dualgate_descriptor)).of_class("thick_oxide")
        dualgate_changed = marker_changed_figures(dualgate_descriptor)
        self.assertIn(("pair_space", "diff", "poly"), dualgate_changed)
        self.assertIn(("layer_space", "nwell"), dualgate_changed)
        self.assertIn(("uncontacted_nm",), dualgate_changed)
        self.assertEqual(
            check_inventory(sources, dualgate_changed, check_stale=False), []
        )

        # Every admitted marker-changeable figure (and stale-entry check).
        self.assertEqual(
            check_inventory(sources, _all_admitted_figures(), check_stale=True),
            [],
        )

    def test_unlisted_reader_of_marker_changed_figure_fails(self) -> None:
        changed = marker_changed_figures(_gf180_dualgate_fixture())
        for label, code, expected in (
            (
                "poly_diff_space",
                'fn f(tech: &Tech) { let _ = tech.space("poly", Some("diff")); }',
                "('pair_space', 'diff', 'poly')",
            ),
            (
                "uncontacted_nm",
                "fn f(pdk: &Pdk) -> i64 { pdk.source_drain.uncontacted_nm }",
                "('uncontacted_nm',)",
            ),
            (
                "nwell_enclosure",
                'fn f(tech: &Tech) { let _ = tech.enclosure("nwell", "diff"); }',
                "('enclosure', 'nwell', 'diff')",
            ),
            (
                "dynamic_width",
                "fn f(tech: &Tech, layer: &str) { let _ = tech.width(layer); }",
                "('dynamic_width',)",
            ),
            (
                "shapes_space_helper",
                'fn f(tech: &Tech) { let _ = spacing::shapes_space(tech, "poly", "diff"); }',
                "('dynamic_space',)",
            ),
            (
                "tech_assoc_width",
                'fn f(tech: &Tech) { let _ = Tech::width(tech, "poly"); }',
                "('layer_width', 'poly')",
            ),
            (
                "tech_assoc_space",
                'fn f(tech: &Tech) { let _ = Tech::space(tech, "poly", Some("diff")); }',
                "('pair_space', 'diff', 'poly')",
            ),
            (
                "tech_assoc_uncontacted_nm",
                "fn f(tech: &Tech) { let _ = Tech::uncontacted_nm(tech); }",
                "('uncontacted_nm',)",
            ),
            (
                "chained_of_class_space",
                'fn f(tech: &Tech) { let _ = tech.of_class("thick_oxide")?.space("poly", Some("diff")); }',
                "('pair_space', 'diff', 'poly')",
            ),
            (
                "local_layer_binding",
                (
                    "fn f(tech: &Tech) -> Result<i64, Error> {\n"
                    '    let rule = tech.layer("poly")?;\n'
                    "    let padding_work = 1 + 2 + 3 + 4 + 5 + 6 + 7 + 8 + 9 + 10;\n"
                    "    let more_work = padding_work * 2 + 123456789;\n"
                    "    Ok(rule.min_width_nm + more_work)\n"
                    "}"
                ),
                "('layer_width', 'poly')",
            ),
            (
                "destructured_layer_binding",
                (
                    "fn f(tech: &Tech) -> Result<i64, Error> {\n"
                    '    let Layer { min_width_nm, .. } = tech.layer("poly")?;\n'
                    "    Ok(*min_width_nm)\n"
                    "}"
                ),
                "('layer_width', 'poly')",
            ),
            (
                "raw_layout_rules_space",
                (
                    "fn f(tech: &Tech) -> Option<i64> {\n"
                    "    tech.pdk().layout.rules.iter()\n"
                    '        .find(|r| r.layer == "poly" && r.other == "diff")\n'
                    "        .and_then(|r| r.space_nm)\n"
                    "}"
                ),
                "('dynamic_pair_space', '*')",
            ),
        ):
            with self.subTest(case=label):
                fake = {f"ledare/layout/rows/unlisted_{label}.rs": code}
                problems = check_inventory(fake, changed, check_stale=False)
                self.assertEqual(len(problems), 1, problems)
                self.assertIn(f"unlisted_{label}.rs", problems[0])
                self.assertIn(expected, problems[0])

    def test_unlisted_reader_of_non_marker_figures_passes(self) -> None:
        """Metals, cuts, and implants cannot be changed by any marker, so a
        module reading only those figures is not flagged."""
        metal_only = {
            "ledare/layout/rows/metal_only.rs": (
                "fn f(tech: &Tech) {\n"
                '    let _ = tech.width("m1");\n'
                '    let _ = tech.space("m1", Some("m2"));\n'
                '    let _ = tech.enclosure("diff", "contact");\n'
                '    let _ = tech.enclosure("nplus", "diff");\n'
                "}\n"
            )
        }
        self.assertEqual(
            check_inventory(metal_only, _all_admitted_figures(), check_stale=False),
            [],
        )


if __name__ == "__main__":
    unittest.main()
