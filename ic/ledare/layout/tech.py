"""A PDK's layout rules, as layout primitives ask for them.

`Tech` wraps the `layout` section of a PDK's descriptor (`LayoutRules` in
ic/ledare/pdk/pdk.proto), and the figures of three of the hazards that its
`signoff` answers: the latch-up distance from a transistor's diffusion to
its tap, by the diffusion's space to an n-well, which the rows keep to and
the sign-off check holds a layout to; the metal around a matched device's
cuts, which the rows and the resistors draw and the sign-off check holds a
layout to; and the limits on the current in wires and cuts and the resistances
that the electromigration check reads (ic/ledare/signoff/electromigration),
which no layout generator does. A rule the descriptor doesn't have is an
error naming it, not a zero.
"""

from __future__ import annotations

import copy
import functools
import itertools
from collections.abc import Callable, Collection, Sequence
from dataclasses import dataclass
from typing import Literal, TypeVar

from ic.ledare.pdk import figures, pdk_pb2
from ic.ledare.pdk.pdk import Pdk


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
REVERSING: tuple[Reversing, ...] = ("bidirectional", "rms")

# The conductors that the electromigration check's network makes nodes of,
# not wires: a contact on one is a node of its own, where its share of the
# shape's current enters, so that the shape joins nothing.
NODE_LAYERS = ("diff", "tap", "poly")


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
        if not self.rules.layers:
            raise TechError(f"{pdk.name}'s descriptor has no layout rules")
        self._layers = {layer.name: layer for layer in self.rules.layers}
        self._cuts = {cut.name: cut for cut in self.rules.cuts}
        self._rules = {(rule.layer, rule.other): rule for rule in self.rules.rules}
        self.metals: tuple[str, ...] = tuple(self.rules.metals)
        # The least space between two layers' shapes, by pair, as
        # spacing.layer_space finds it, kept as long as this Tech.
        self.spaces: dict[tuple[str, str], int] = {}
        # Each layer's wide metal rule, its width and space, as wide_space
        # asks it of millions of pairs of shapes in a large lowering.
        self._wide: dict[str, tuple[int, int]] = {}
        # The rows' figures that a block's `least_spaces` keeps at the
        # PDK's least, "poly" (poly to diffusion) and "diff" (a step's
        # wider gate), which `Layout.state` sets before the rows are drawn.
        self.least_rows: set[str] = set()

    def with_least_rows(self, rows: Collection[str]) -> Tech:
        """These rules with the rows' figures that `rows` names at the PDK's
        least (`least_rows`), a layout's own option, sharing what the PDK
        alone decides and the caches of it (`spaces`, the wide metal's
        figures): as a snapshot of a layout keeps the layout's options,
        which a later statement of the layout's doesn't change."""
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
        return -(-value // self.grid) * self.grid

    def snap_down(self, value: int) -> int:
        return value // self.grid * self.grid

    def has(self, layer: str) -> bool:
        return layer in self._layers

    def layer(self, name: str) -> pdk_pb2.Layer:
        layer = self._layers.get(name)
        if layer is None:
            raise TechError(f"{self.name} has no layer {name!r}")
        return layer

    def width(self, layer: str) -> int:
        """The minimum width of `layer`'s shapes."""
        return self._required(self.layer(layer).min_width_nm, f"{layer} width")

    def relaxed_width(self, layer: str) -> int | None:
        """The width that G13 draws a least-width line of metal `layer`
        at: its least width increased by the descriptor's
        `relaxed_line_width_percent` of it, the increase rounded up to the
        grid. None for a layer that isn't a metal, or on a PDK whose
        descriptor gives no such figure."""
        if layer not in self.metals or not self.rules.HasField(
            "relaxed_line_width_percent"
        ):
            return None
        percent = self.rules.relaxed_line_width_percent
        return self.width(layer) + self.snap_up(
            (self.width(layer) * percent + 99) // 100
        )

    def relaxed_end_cap(self) -> int | None:
        """The end cap that G13 draws a gate's poly at past the diffusion,
        at a finger's free end: the least (`extension` of poly past
        diffusion) increased by the descriptor's `relaxed_end_cap_percent`
        of it, the increase rounded up to the grid. None on a PDK whose
        descriptor gives no such figure."""
        if not self.rules.HasField("relaxed_end_cap_percent"):
            return None
        least = self.extension("poly", "diff")
        percent = self.rules.relaxed_end_cap_percent
        return least + self.snap_up((least * percent + 99) // 100)

    def relaxed_enclosure(self, layer: str, cut: str) -> Enclosure | None:
        """The enclosure of `cut` by metal `layer` that G13 draws: each of
        the least enclosure's figures, on the sides and at the ends,
        increased by the descriptor's `relaxed_enclosure_percent` of it,
        the increase rounded up to the grid. None for a layer that isn't a
        metal, or on a PDK whose descriptor gives no such figure."""
        if layer not in self.metals or not self.rules.HasField(
            "relaxed_enclosure_percent"
        ):
            return None
        least = self.enclosure(layer, cut)
        percent = self.rules.relaxed_enclosure_percent
        sides, ends = (
            n + self.snap_up((n * percent + 99) // 100)
            for n in (least.sides, least.ends)
        )
        return Enclosure(sides, ends)

    def _relaxed(self, least: int, percent: str) -> int | None:
        """`least` increased by the descriptor's `percent` field of it, the
        increase rounded up to the grid; None where it's unset."""
        if not self.rules.HasField(percent):
            return None
        return least + self.snap_up((least * getattr(self.rules, percent) + 99) // 100)

    def relaxed_space(self, layer: str, other: str | None = None) -> int | None:
        """Ledare's drawn space, beyond the PDK's least (`space`), which
        stays the PDK's: between two nets' shapes of a metal `layer`, by
        the descriptor's `relaxed_space_percent` (GF180MCU's 5.3 item 2 and
        DFM.2), and between poly and diffusion or a tap, by
        `relaxed_poly_to_diffusion_percent` (DFM.7 and DFM.8). None for
        other layers, or on a PDK whose descriptor gives no such figure."""
        if other is None or other == layer:
            if layer not in self.metals:
                return None
            return self._relaxed(self.space(layer), "relaxed_space_percent")
        if "poly" in (layer, other) and {layer, other} & {"diff", "tap"}:
            if "poly" in self.least_rows:
                return None
            return self._relaxed(
                self.space(layer, other), "relaxed_poly_to_diffusion_percent"
            )
        return None

    def drawn_space(self, layer: str, other: str | None = None) -> int:
        """The space at which the layout places shapes of `layer`, or of
        `layer` and `other`, where a block states no `least_spaces`: the
        relaxed space where the PDK gives the figure (`relaxed_space`),
        else the least (`space`)."""
        relaxed = self.relaxed_space(layer, other)
        return self.space(layer, other) if relaxed is None else relaxed

    def relaxed_step_end(self, end: int) -> int:
        """A wider gate's end region, `end` long at the least, where a row
        steps to narrower neighbours, lengthened by the descriptor's
        `relaxed_step_percent` (GF180MCU's DFM.11); `end` where it's
        unset."""
        if "diff" in self.least_rows:
            return end
        relaxed = self._relaxed(end, "relaxed_step_percent")
        return end if relaxed is None else relaxed

    def space(self, layer: str, other: str | None = None) -> int:
        """The minimum space between shapes of `layer`, or between `layer`'s
        and `other`'s."""
        if other is None or other == layer:
            return self._required(self.layer(layer).min_space_nm, f"{layer} space")
        return self._field(layer, other, "space_nm", f"space from {layer} to {other}")

    def wide_space(self, layer: str, width: int) -> int:
        """The space that other shapes of `layer` keep from one at least
        `width` wide both ways, if that makes it wide metal, which needs
        more than `space`; 0 otherwise."""
        wide = self._wide.get(layer)
        if wide is None:
            rule = self.layer(layer)
            wide = self._wide[layer] = (rule.wide_width_nm, rule.wide_space_nm)
        if wide[0] and width >= wide[0]:
            return wide[1]
        return 0

    def area(self, layer: str) -> int:
        """The minimum area of `layer`'s shapes, in nm^2; 0 if none."""
        return self.layer(layer).min_area_nm2

    def enclosure(self, layer: str, other: str) -> Enclosure:
        """How far `layer` must enclose `other`."""
        sides = self._field(
            layer, other, "enclosure_nm", f"enclosure of {other} by {layer}"
        )
        rule = self._rules[(layer, other)]
        return Enclosure(sides, max(sides, rule.end_enclosure_nm))

    def extension(self, layer: str, other: str) -> int:
        """How far `layer` must extend past the edges of `other` it crosses."""
        return self._field(
            layer, other, "extension_nm", f"extension of {layer} past {other}"
        )

    def cut(self, name: str) -> pdk_pb2.Cut:
        cut = self._cuts.get(name)
        if cut is None:
            raise TechError(f"{self.name} has no cut layer {name!r}")
        return cut

    def cut_between(self, below: str, above: str) -> pdk_pb2.Cut:
        """The cut that joins conductor `below` to `above`."""
        for cut in self.rules.cuts:
            if below in cut.below and cut.above == above:
                return cut
        raise TechError(f"{self.name} has no cut from {below} to {above}")

    @functools.cached_property
    def conductors(self) -> tuple[str, ...]:
        """The conductors that cuts join, bottom up, starting with the first
        one above diffusion and poly ("li" or "m1")."""
        stack: list[str] = []
        for cut in self.rules.cuts:
            if cut.above not in stack:
                stack.append(cut.above)
        return tuple(stack)

    def stack(self, bottom: str, top: str) -> list[pdk_pb2.Cut]:
        """The cuts from conductor `bottom` up to `top`, in order; `bottom`
        may also be diffusion, a tap or poly."""
        cuts: list[pdk_pb2.Cut] = []
        layer = bottom
        while layer != top:
            cut = next((c for c in self.rules.cuts if layer in c.below), None)
            if cut is None:
                raise TechError(f"{self.name} has no way from {bottom} up to {top}")
            cuts.append(cut)
            layer = cut.above
        return cuts

    def connects(self, cut: str) -> tuple[str, ...]:
        """The conductors that `cut` joins."""
        c = self.cut(cut)
        return (*c.below, c.above)

    def end_pad_layers(self, cut: str) -> tuple[str, ...]:
        """The conductors on which the PDK's end-pad guideline asks for a
        pad wider than a narrow line at `cut`'s end (`Cut.end_pad_layers`
        in pdk.proto): none on a PDK without one."""
        return tuple(self.cut(cut).end_pad_layers)

    def is_cut(self, layer: str) -> bool:
        return layer in self._cuts

    def is_conductor(self, layer: str) -> bool:
        """Whether shapes on `layer` carry nets (cuts excluded)."""
        return layer in self._conducting

    @functools.cached_property
    def _conducting(self) -> frozenset[str]:
        # A set, as a lowering's proof asks it of millions of pairs of shapes.
        return frozenset(
            layer for cut in self.rules.cuts for layer in (*cut.below, cut.above)
        )

    @functools.cached_property
    def wires(self) -> tuple[str, ...]:
        """The conductors that the electromigration check's network makes
        wires of, which carry current along them: every conductor that cuts
        join but diffusion, taps and poly (`NODE_LAYERS`), bottom up, then
        those that only a cut's `below` names, such as the top plate of MIM
        capacitors."""
        found = [layer for layer in self.conductors if layer not in NODE_LAYERS]
        for cut in self.rules.cuts:
            for layer in cut.below:
                if layer not in NODE_LAYERS and layer not in found:
                    found.append(layer)
        return tuple(found)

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
        ic/ledare/layout/taps/taps.py measures it). A rule of one step
        asks no space. Raises TechError where the descriptor gives no figure,
        as the rows draw their taps by it: where it leaves the hazard
        unanswered, answers it by a deck or as unchecked, or gives the class
        no rule; and where a rule's steps don't start at a space of 0, or a
        rule of several steps gives no reach."""
        hazard = figures.required(
            self.pdk.descriptor.signoff.tap_distance,
            "tap_distance",
            pdk=self.name,
            error=TechError,
        )
        rules = [
            rule
            for rule in hazard.limits.rules
            if rule.device_class == device_class and rule.steps
        ]
        if not rules:
            raise TechError(
                f"{self.name}'s descriptor gives no tap distance of "
                f"{device_class} devices"
            )
        distances: list[int] = []
        for rule in rules:
            if rule.steps[0].well_space_nm != 0:
                raise TechError(
                    f"{self.name}'s descriptor gives {device_class} devices a tap "
                    "distance whose steps don't start at a well space of 0"
                )
            if len(rule.steps) == 1:
                distances.append(rule.steps[0].distance_nm)
                continue
            if rule.well_space_within_nm <= 0:
                raise TechError(
                    f"{self.name}'s descriptor gives {device_class} devices a tap "
                    "distance of several steps without the reach of the space "
                    "that they step by (well_space_within_nm)"
                )
            # A rule's steps are from the least well space up, as
            # tech_test.py's DescriptorTest requires.
            space = well_space(rule.well_space_within_nm)
            distances.append(
                [s.distance_nm for s in rule.steps if s.well_space_nm <= space][-1]
            )
        return min(distances)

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
        base = self.tap_distance(device_class, well_space)
        ways: list[list[tuple[int, int] | None]] = []
        for rule in self.pdk.descriptor.signoff.tap_distance.limits.rules:
            if rule.device_class != device_class or len(rule.steps) < 2:
                continue
            within = rule.well_space_within_nm
            space = well_space(within)
            ways.append(
                [None]
                + [
                    (within, s.well_space_nm)
                    for s in rule.steps
                    if s.well_space_nm > space
                ]
            )
        found: dict[tuple[tuple[int, int], ...], int] = {(): base}
        for combination in itertools.product(*ways):
            needs = _needs(combination)
            if needs not in found:
                least = dict(needs)

                def wider(within: int, least: dict[int, int] = least) -> float:
                    return max(well_space(within), least.get(within, 0))

                found[needs] = self.tap_distance(device_class, wider)
        return sorted(
            (allowed, needs)
            for needs, allowed in found.items()
            if not any(
                other != needs and more >= allowed and _covers(needs, other)
                for other, more in found.items()
            )
        )

    def holds_matched_cuts(self) -> bool:
        """Whether the descriptor gives figures for the metal around a
        matched device's cuts (`Signoff.matched_cuts`), by which the rows and
        the resistors draw them, rather than answering the hazard as
        unchecked. Raises TechError as `matched_enclosure` does."""
        self.matched_enclosure("", "")
        return self.pdk.descriptor.signoff.matched_cuts.HasField("limits")

    def matched_enclosure(self, layer: str, cut: str) -> int:
        """How far `layer` must enclose `cut` on every side over a matched
        device's cuts, in nm, by the descriptor's answer to the matched cuts
        (`Signoff.matched_cuts`), by which the rows and the resistors draw
        them: its
        figure for the pair, or 0 where it gives none, or answers the hazard
        as unchecked, so that the rows draw the layer's own enclosure
        (`enclosure`). Raises TechError where it leaves the hazard
        unanswered, or answers it by a deck, which gives the rows no
        figure."""
        hazard = self.pdk.descriptor.signoff.matched_cuts
        answer = hazard.WhichOneof("answer")
        if answer is None or answer == "deck":
            how = "doesn't answer" if answer is None else "answers by a deck"
            raise TechError(
                f"{self.name}'s descriptor {how} the matched cuts "
                "(signoff.matched_cuts), by whose figures the rows draw the metal "
                "around a matched device's cuts: give them, or answer it as "
                "unchecked"
            )
        if answer == "unchecked":
            return 0
        figures.required(hazard, "matched_cuts", pdk=self.name, error=TechError)
        return max(
            (
                e.enclosure_nm
                for e in hazard.limits.enclosures
                if e.cut == cut and e.layer == layer
            ),
            default=0,
        )

    @property
    def _electromigration(self) -> pdk_pb2.ElectromigrationRules:
        """The figures of the descriptor's answer to the electromigration
        hazard (`Signoff.electromigration`), its limits and resistances:
        empty where it answers by a deck or as unchecked."""
        return self.pdk.descriptor.signoff.electromigration.limits

    @property
    def current_limits(self) -> bool:
        """Whether the descriptor gives electromigration limits."""
        return bool(self._electromigration.columns)

    @property
    def unlimited(self) -> frozenset[str]:
        """The wires and cuts that no source limits, which the
        electromigration check reports as unchecked."""
        return frozenset(self._electromigration.unlimited)

    def limit_column(self, temperature_c: float) -> pdk_pb2.CurrentLimits:
        """The limits that hold at a junction temperature of
        `temperature_c`: the column of the coolest temperature that the
        descriptor tabulates at or above it, as every limit falls with
        temperature. Raises TechError if the descriptor gives no limits, or
        none at so hot a junction: a limit is never extrapolated."""
        columns = sorted(
            self._electromigration.columns,
            key=lambda column: column.temperature.celsius,
        )
        if not columns:
            raise TechError(
                f"{self.name}'s descriptor gives no electromigration limits"
            )
        for column in columns:
            if column.temperature.celsius >= temperature_c:
                return column
        tabulated = ", ".join(f"{c.temperature.celsius:g}" for c in columns)
        raise TechError(
            f"no source covers {self.name} at {temperature_c:g} °C: its "
            f"electromigration limits are tabulated at {tabulated} °C, and a "
            "limit is never extrapolated"
        )

    def current_limit(self, layer: str, temperature_c: float, below: str = "") -> float:
        """The most average current, in mA, of a wire on `layer`, per um of
        its drawn width, or of a cut on cut layer `layer`, per cut, on
        `below` for a contact (GF180MCU's POLY2 contact has its own), at a
        junction temperature of `temperature_c` (`limit_column`): the
        unidirectional figure, of a steady current or one always pulsed in
        the same direction, which every source gives."""
        found: float = self._limit(layer, temperature_c, below).unidirectional_ma
        return found

    def gives(
        self, layer: str, temperature_c: float, figure: Reversing, below: str = ""
    ) -> bool:
        """Whether the descriptor gives `layer`, on `below`, a `figure` of a
        current that reverses at `temperature_c`: "bidirectional", the
        average over the direction with the higher peak (GF180MCU's), or
        "rms" (SKY130's metals')."""
        return getattr(self._limit(layer, temperature_c, below), f"{figure}_ma") > 0

    def reversing_limit(
        self, layer: str, temperature_c: float, figure: Reversing, below: str = ""
    ) -> float:
        """The `figure` of a current that reverses on `layer`, on `below`, at
        `temperature_c`, in mA per um or per cut: "bidirectional", of the
        average over the direction with the higher peak, or "rms". Raises
        TechError where the descriptor gives none (0, as sky130A's
        bidirectional figures are), so that a missing figure can't pass for
        a limit (`gives`)."""
        value: float = getattr(self._limit(layer, temperature_c, below), f"{figure}_ma")
        if not value > 0:
            column = self.limit_column(temperature_c)
            on = f" on {below}" if below else ""
            raise TechError(
                f"{self.name}'s electromigration limits at "
                f"{column.temperature.celsius:g} °C give no {figure} figure of "
                f"{layer}{on}"
            )
        return value

    def _limit(
        self, layer: str, temperature_c: float, below: str = ""
    ) -> pdk_pb2.CurrentLimit:
        """The descriptor's entry of `layer`'s limits, on `below`, at
        `temperature_c`, whose figures only this class reads."""
        column = self.limit_column(temperature_c)
        if layer in self.unlimited:
            raise TechError(
                f"{self.name} limits no current of {layer}: it is unlimited"
            )
        found = _entry(
            [limit for limit in column.limits if limit.layer == layer],
            below=below,
        )
        if found is None:
            on = f" on {below}" if below else ""
            raise TechError(
                f"{self.name}'s electromigration limits at "
                f"{column.temperature.celsius:g} °C give no one limit of {layer}{on}"
            )
        return found

    def resistance(
        self, layer: str, corner: Resistances, below: str = "", implant: str = ""
    ) -> float:
        """The resistance of a conductor on `layer` per square, or of a cut
        on cut layer `layer` per cut, in ohms, at `corner` of the
        extraction: for a contact, on `below` ("diff", "tap" or "poly"), and
        on diffusion or a tap, through `implant` ("nplus" or "pplus")."""
        found = _entry(
            [
                entry
                for entry in self._electromigration.resistances
                if entry.layer == layer
            ],
            below=below,
            implant=implant,
        )
        if found is None:
            on = (f" on {below}" if below else "") + (
                f" through {implant}" if implant else ""
            )
            raise TechError(
                f"{self.name}'s descriptor gives no one resistance of {layer}{on}"
            )
        value: float = getattr(found, f"{corner}_ohms")
        return value

    def _field(self, layer: str, other: str, field: str, what: str) -> int:
        rule = self._rules.get((layer, other))
        if rule is None or not rule.HasField(field):
            raise TechError(f"{self.name}'s layout rules don't give the {what}")
        value: int = getattr(rule, field)
        return value

    def _required(self, value: int, what: str) -> int:
        if value <= 0:
            raise TechError(f"{self.name}'s layout rules don't give the {what}")
        return value


E = TypeVar("E", pdk_pb2.CurrentLimit, pdk_pb2.LayerResistance)


def _entry(entries: Sequence[E], below: str = "", implant: str = "") -> E | None:
    """The entry of `entries`, a layer's limits or resistances, for a cut
    on `below` through `implant`: the one that names them, else the one
    that leaves them empty, for every conductor or implant that no other
    entry names; None if there is no one such entry."""
    fields = ("below", "implant")
    wanted = {"below": below, "implant": implant}

    def matches(entry: E) -> bool:
        return all(getattr(entry, name, "") in ("", wanted[name]) for name in fields)

    def named(entry: E) -> int:
        return sum(bool(getattr(entry, name, "")) for name in fields)

    candidates = [entry for entry in entries if matches(entry)]
    if not candidates:
        return None
    most = max(named(entry) for entry in candidates)
    chosen = [entry for entry in candidates if named(entry) == most]
    return chosen[0] if len(chosen) == 1 else None


def _needs(
    combination: Sequence[tuple[int, int] | None],
) -> tuple[tuple[int, int], ...]:
    """The spaces that a combination of rules' steps needs, each rule's
    space by its reach, or none for a rule at its step already: by reach,
    the widest that any rule of that reach needs."""
    widest: dict[int, int] = {}
    for need in combination:
        if need is not None:
            within, space = need
            widest[within] = max(widest.get(within, 0), space)
    return tuple(sorted(widest.items()))


def _covers(needs: Sequence[tuple[int, int]], other: Sequence[tuple[int, int]]) -> bool:
    """Whether `needs` asks at least `other`'s spaces, each of its reaches."""
    asked = dict(needs)
    return all(asked.get(within, 0) >= space for within, space in other)
