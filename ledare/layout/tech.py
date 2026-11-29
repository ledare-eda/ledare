# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A PDK's layout rules, as layout primitives ask for them.

`Tech` wraps the `layout` section of a PDK's descriptor (`LayoutRules` in
ledare/pdk/pdk.proto), and the figures of three of the hazards that its
`signoff` answers: the latch-up distance from a transistor's diffusion to
its tap, by the diffusion's space to an n-well, which the rows keep to and
the sign-off check holds a layout to; the metal around a matched device's
cuts, which the rows and the resistors draw and the sign-off check holds a
layout to; and the limits on the current in wires and cuts and the resistances
that the electromigration check reads (ledare/signoff/electromigration),
which no layout generator does. A rule the descriptor doesn't have is an
error naming it, not a zero.

The rules are computed in Rust, by the crate `tech` (tech.rs), which this
module's `Tech` holds and calls through ledare.layout._core
(proposals/done/rows_in_rust.md, step 5): this module converts its values,
returns the descriptor's messages that it names, and keeps what a layout
states of its own, the rows' figures at the least (`least_rows`).
"""

from __future__ import annotations

import copy
import functools
from collections.abc import Callable, Collection, Sequence
from dataclasses import dataclass
from typing import Literal

from ledare.layout import _core
from ledare.layout.geometry import Rect
from ledare.pdk import pdk_pb2
from ledare.pdk.pdk import Pdk


class TechError(ValueError):
    """A layout needs a layer or rule that the PDK's descriptor doesn't have."""


# The sets of resistances that a descriptor gives each conductor and cut
# (`LayerResistance`): typical, and at the extraction's high and low
# corners.
Resistances = Literal["typical", "high", "low"]
RESISTANCES: tuple[Resistances, ...] = ("typical", "high", "low")

# The figures that a descriptor may give of a current that reverses, beside
# the unidirectional one of a steady current, which every source gives
# (`CurrentLimit`): the bidirectional, of the average over the direction
# with the higher peak, and the RMS.
Reversing = Literal["bidirectional", "rms"]

# The conductors that the electromigration check's network makes nodes of,
# not wires: a contact on one is a node of its own, where its share of the
# shape's current enters, so that the shape joins nothing.
NODE_LAYERS: tuple[str, ...] = tuple(_core.node_layers())


class _Memo[K, V](dict[K, V]):
    """What the rules in Rust gave for each argument, kept as long as the
    rules, where a call through the extension measured slower than
    Python's own lookup did (proposals/done/rows_in_rust.md, "The extension"):
    a lowering asks some of them of millions of shapes. An error is not
    kept, so it is raised at every call."""

    __slots__ = ("_compute",)

    def __init__(self, compute: Callable[[K], V]) -> None:
        super().__init__()
        self._compute = compute

    def __missing__(self, key: K) -> V:
        value = self[key] = self._compute(key)
        return value


@dataclass(frozen=True)
class Enclosure:
    """How far a layer must enclose another: on every side, and on two
    opposite sides (the ends)."""

    sides: int
    ends: int


class Tech:
    """The layout rules of a PDK."""

    def __init__(self, pdk: Pdk) -> None:
        self.pdk = pdk
        self.rules: pdk_pb2.LayoutRules = pdk.descriptor.layout
        # The rules, in Rust, which read a copy of the descriptor: a change
        # to `pdk.descriptor` after this reaches none of them.
        self._descriptor = pdk.descriptor.SerializeToString()
        core = self._core = _core.Tech(self._descriptor, TechError)
        self.metals: tuple[str, ...] = tuple(self.rules.metals)
        # The messages that the rules name by their index.
        layers, cuts = tuple(self.rules.layers), tuple(self.rules.cuts)
        self._cuts = cuts
        # What the PDK alone decides, by name, as a call through the
        # extension cost more than Python's dicts did (`_Memo`).
        self._has = _Memo(core.has)
        self._is_cut = _Memo(core.is_cut)
        self._layer = _Memo(lambda name: layers[core.layer(name)])
        self._cut = _Memo(lambda name: cuts[core.cut(name)])
        # Each layer's wide metal space, by width, as wide_space asks it of
        # millions of pairs of shapes in a large lowering.
        self._wide: _Memo[str, _Memo[int, int]] = _Memo(
            lambda layer: _Memo(functools.partial(core.wide_space, layer))
        )
        # The rows' figures that a block's `least_spaces` keeps at the
        # PDK's least, "poly" (poly to diffusion) and "diff" (a step's
        # wider gate), which `Layout.state` sets before the rows are drawn.
        # The layout's own option, not the PDK's, so it is kept here and
        # given to each rule that reads it, as the rows' request gives it
        # beside the rules; its callers change it in place.
        self.least_rows: set[str] = set()

    def with_least_rows(self, rows: Collection[str]) -> Tech:
        """These rules with the rows' figures that `rows` names at the PDK's
        least (`least_rows`), a layout's own option, sharing what the PDK
        alone decides and the caches of it (the rules in Rust):
        as a snapshot of a layout keeps the layout's options, which a later
        statement of the layout's doesn't change."""
        copied = copy.copy(self)
        copied.least_rows = set(rows)
        return copied

    @property
    def name(self) -> str:
        return self.pdk.name

    @property
    def grid(self) -> int:
        """The manufacturing grid, in nm."""
        return self.pdk.grid_nm

    def snap_up(self, value: int) -> int:
        """`value` rounded up to the grid."""
        return self._core.snap_up(value)

    def snap_down(self, value: int) -> int:
        return self._core.snap_down(value)

    def has(self, layer: str) -> bool:
        return self._has[layer]

    def layer(self, name: str) -> pdk_pb2.Layer:
        return self._layer[name]

    def width(self, layer: str) -> int:
        """The minimum width of `layer`'s shapes."""
        return self._core.width(layer)

    def relaxed_width(self, layer: str) -> int | None:
        """The width that G13 draws a least-width line of metal `layer`
        at: its least width increased by the descriptor's
        `relaxed_line_width_percent` of it, the increase rounded up to the
        grid. None for a layer that isn't a metal, or on a PDK whose
        descriptor gives no such figure."""
        return self._core.relaxed_width(layer)

    def relaxed_end_cap(self) -> int | None:
        """The end cap that G13 draws a gate's poly at past the diffusion,
        at a finger's free end: the least (`extension` of poly past
        diffusion) increased by the descriptor's `relaxed_end_cap_percent`
        of it, the increase rounded up to the grid. None on a PDK whose
        descriptor gives no such figure."""
        return self._core.relaxed_end_cap()

    def relaxed_enclosure(self, layer: str, cut: str) -> Enclosure | None:
        """The enclosure of `cut` by metal `layer` that G13 draws: each of
        the least enclosure's figures, on the sides and at the ends,
        increased by the descriptor's `relaxed_enclosure_percent` of it,
        the increase rounded up to the grid. None for a layer that isn't a
        metal, or on a PDK whose descriptor gives no such figure."""
        found = self._core.relaxed_enclosure(layer, cut)
        return None if found is None else Enclosure(*found)

    def relaxed_space(self, layer: str, other: str | None = None) -> int | None:
        """Ledare's drawn space, beyond the PDK's least (`space`), which
        stays the PDK's: between two nets' shapes of a metal `layer`, by
        the descriptor's `relaxed_space_percent` (GF180MCU's 5.3 item 2 and
        DFM.2), and between poly and diffusion or a tap, by
        `relaxed_poly_to_diffusion_percent` (DFM.7 and DFM.8). None for
        other layers, or on a PDK whose descriptor gives no such figure."""
        return self._core.relaxed_space(layer, other, self.least_rows)

    def drawn_space(self, layer: str, other: str | None = None) -> int:
        """The space at which the layout places shapes of `layer`, or of
        `layer` and `other`, where a block states no `least_spaces`: the
        relaxed space where the PDK gives the figure (`relaxed_space`),
        else the least (`space`)."""
        return self._core.drawn_space(layer, other, self.least_rows)

    def space(self, layer: str, other: str | None = None) -> int:
        """The minimum space between shapes of `layer`, or between `layer`'s
        and `other`'s."""
        return self._core.space(layer, other)

    def wide_space(self, layer: str, width: int) -> int:
        """The space that other shapes of `layer` keep from one at least
        `width` wide both ways, if that makes it wide metal, which needs
        more than `space`; 0 otherwise."""
        return self._wide[layer][width]

    def area(self, layer: str) -> int:
        """The minimum area of `layer`'s shapes, in nm^2; 0 if none."""
        return self._core.area(layer)

    def enclosure(self, layer: str, other: str) -> Enclosure:
        """How far `layer` must enclose `other`."""
        return Enclosure(*self._core.enclosure(layer, other))

    def extension(self, layer: str, other: str) -> int:
        """How far `layer` must extend past the edges of `other` it crosses."""
        return self._core.extension(layer, other)

    def cut(self, name: str) -> pdk_pb2.Cut:
        return self._cut[name]

    def cut_between(self, below: str, above: str) -> pdk_pb2.Cut:
        """The cut that joins conductor `below` to `above`."""
        return self._cuts[self._core.cut_between(below, above)]

    @functools.cached_property
    def conductors(self) -> tuple[str, ...]:
        """The conductors that cuts join, bottom up, starting with the first
        one above diffusion and poly ("li" or "m1")."""
        return tuple(self._core.conductors())

    def stack(self, bottom: str, top: str) -> list[pdk_pb2.Cut]:
        """The cuts from conductor `bottom` up to `top`, in order; `bottom`
        may also be diffusion, a tap or poly."""
        return [self._cuts[i] for i in self._core.stack(bottom, top)]

    def connects(self, cut: str) -> tuple[str, ...]:
        """The conductors that `cut` joins."""
        return tuple(self._core.connects(cut))

    def end_pad_layers(self, cut: str) -> tuple[str, ...]:
        """The conductors on which the PDK's end-pad guideline asks for a
        pad wider than a narrow line at `cut`'s end (`Cut.end_pad_layers`
        in pdk.proto): none on a PDK without one."""
        return tuple(self._core.end_pad_layers(cut))

    def end_pad_reach(self, layer: str, cut: str) -> int | None:
        """How far the pad that the PDK's end-pad guideline asks for at
        `cut`'s end of a narrow line of `layer` reaches past the line's
        sides, and past the cut along the line: the cut's end enclosure by
        `layer`, which G13 draws and the lowering keeps room for. None where
        the guideline asks for no pad on `layer` at `cut`."""
        return self._core.end_pad_reach(layer, cut)

    def end_pad_candidates(
        self, cut_layer: str, cut: Rect, layer: str, connected: Sequence[Rect]
    ) -> list[tuple[Rect, Rect]]:
        """The ends of narrow lines of `layer` at the cut `cut` of layer
        `cut_layer`, among `connected`, the cut's net's rectangles of
        `layer`, as the PDK's end-pad guideline reads them, each with the
        pad that it asks for there: G13's reading, which the routing
        lowering's rooms of the end pads read too (the crate `end_pads`)."""
        return [
            (Rect(*line), Rect(*pad))
            for line, pad in self._core.end_pad_candidates(
                cut_layer, cut, layer, connected
            )
        ]

    def end_room_growth(self, layer: str) -> int:
        """How far the routing lowering's room of an end pad on `layer`
        reaches past the pad on every side, for another net's line that
        G13's width pass widens toward it: half the relaxed width's
        increase, rounded up to the grid; 0 where the PDK gives no relaxed
        width. A cell's box holds the room less this."""
        return self._core.end_room_growth(layer)

    @property
    def descriptor_bytes(self) -> bytes:
        """The descriptor's bytes that the rules were made of, for a crate
        that reads them as these rules do, whatever the descriptor became
        after."""
        return self._descriptor

    def is_cut(self, layer: str) -> bool:
        return self._is_cut[layer]

    def is_conductor(self, layer: str) -> bool:
        """Whether shapes on `layer` carry nets (cuts excluded)."""
        return layer in self._conducting

    @functools.cached_property
    def _conducting(self) -> frozenset[str]:
        # A set, as a lowering's proof asks it of millions of pairs of shapes.
        return frozenset(self._core.conducting())

    @functools.cached_property
    def wires(self) -> tuple[str, ...]:
        """The conductors that the electromigration check's network makes
        wires of, which carry current along them: every conductor that cuts
        join but diffusion, taps and poly (`NODE_LAYERS`), bottom up, then
        those that only a cut's `below` names, such as the top plate of MIM
        capacitors."""
        return tuple(self._core.wires())

    def tap_distance(
        self, device_class: str, well_space: Callable[[int], float]
    ) -> int:
        """How far any point of a transistor's diffusion, of `device_class`,
        may be from the contacts of the nearest tap of its well or of the
        substrate, so that it can't latch up, in nm: the least that the
        class's rules allow (`Signoff.tap_distance`), each rule the distance
        of its last step at or below the least space from an n-well to
        n-type diffusion outside n-wells within the rule's reach of the
        diffusion (`TapRule.well_space_within_nm`), which `well_space` gives,
        in nm, for a reach in nm (math.inf where there is none;
        ledare/layout/rows/taps/taps.py measures it). A rule of one step
        asks no space. Raises TechError where the descriptor gives no figure,
        as the rows draw their taps by it: where it leaves the hazard
        unanswered, answers it by a deck or as unchecked, or gives the class
        no rule; and where a rule's steps don't start at a space of 0, or a
        rule of several steps gives no reach."""
        return self._core.tap_distance(device_class, well_space)

    def tap_limits(
        self, device_class: str, well_space: Callable[[int], float]
    ) -> list[tuple[int, tuple[tuple[int, int], ...]]]:
        """What the class's rules allow (`tap_distance`) at the spaces from an
        n-well that `well_space` gives, by reach, and at each wider space at
        which a rule of several steps allows more: each distance with the
        spaces that it needs beyond those, as (reach, space) pairs, none for
        the first, from the least distance up, but those whose spaces cover
        another's that allows as much. As a wider space never allows less
        (tech_test.py's `DescriptorTest`), each distance holds wherever its
        spaces do (decisions/rows.md, "As a lowering spreads the rows,
        ...")."""
        return self._core.tap_limits(device_class, well_space)

    def holds_matched_cuts(self) -> bool:
        """Whether the descriptor gives figures for the metal around a
        matched device's cuts (`Signoff.matched_cuts`), by which the rows and
        the resistors draw them, rather than answering the hazard as
        unchecked. Raises TechError as `matched_enclosure` does."""
        return self._core.holds_matched_cuts()

    def matched_enclosure(self, layer: str, cut: str) -> int:
        """How far `layer` must enclose `cut` on every side over a matched
        device's cuts, in nm, by the descriptor's answer to the matched cuts
        (`Signoff.matched_cuts`), by which the rows and the resistors draw
        them: its figure for the pair, or 0 where it gives none, or answers
        the hazard as unchecked, so that the rows draw the layer's own
        enclosure (`enclosure`). Raises TechError where it leaves the hazard
        unanswered, or answers it by a deck, which gives the rows no
        figure."""
        return self._core.matched_enclosure(layer, cut)

    @property
    def current_limits(self) -> bool:
        """Whether the descriptor gives electromigration limits."""
        return self._core.current_limits()

    @functools.cached_property
    def unlimited(self) -> frozenset[str]:
        """The wires and cuts that no source limits, which the
        electromigration check reports as unchecked."""
        return frozenset(self._core.unlimited())

    def limit_column(self, temperature_c: float) -> pdk_pb2.CurrentLimits:
        """The limits that hold at a junction temperature of
        `temperature_c`: the column of the coolest temperature that the
        descriptor tabulates at or above it, as every limit falls with
        temperature. Raises TechError if the descriptor gives no limits, or
        none at so hot a junction: a limit is never extrapolated."""
        signoff = self.pdk.descriptor.signoff
        columns = signoff.electromigration.limits.columns
        return columns[self._core.limit_column(temperature_c)]

    def current_limit(self, layer: str, temperature_c: float, below: str = "") -> float:
        """The most average current, in mA, of a wire on `layer`, per um of
        its drawn width, or of a cut on cut layer `layer`, per cut, on
        `below` for a contact (GF180MCU's POLY2 contact has its own), at a
        junction temperature of `temperature_c` (`limit_column`): the
        unidirectional figure, of a steady current or one always pulsed in
        the same direction, which every source gives."""
        return self._core.current_limit(layer, temperature_c, below)

    def gives(
        self, layer: str, temperature_c: float, figure: Reversing, below: str = ""
    ) -> bool:
        """Whether the descriptor gives `layer`, on `below`, a `figure` of a
        current that reverses at `temperature_c`: "bidirectional", the
        average over the direction with the higher peak (GF180MCU's), or
        "rms" (SKY130's metals')."""
        return self._core.gives(layer, temperature_c, figure, below)

    def reversing_limit(
        self, layer: str, temperature_c: float, figure: Reversing, below: str = ""
    ) -> float:
        """The `figure` of a current that reverses on `layer`, on `below`, at
        `temperature_c`, in mA per um or per cut: "bidirectional", of the
        average over the direction with the higher peak, or "rms". Raises
        TechError where the descriptor gives none (0, as sky130A's
        bidirectional figures are), so that a missing figure can't pass for
        a limit (`gives`)."""
        return self._core.reversing_limit(layer, temperature_c, figure, below)

    def resistance(
        self, layer: str, corner: Resistances, below: str = "", implant: str = ""
    ) -> float:
        """The resistance of a conductor on `layer` per square, or of a cut
        on cut layer `layer` per cut, in ohms, at `corner` of the
        extraction: for a contact, on `below` ("diff", "tap" or "poly"), and
        on diffusion or a tap, through `implant` ("nplus" or "pplus")."""
        return self._core.resistance(layer, corner, below, implant)
