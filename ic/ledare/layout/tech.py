"""A PDK's layout rules, as layout primitives ask for them.

`Tech` wraps the `layout` section of a PDK's descriptor (`LayoutRules` in
ic/ledare/pdk/pdk.proto). A rule the descriptor doesn't have is an error
naming it, not a zero.
"""

from __future__ import annotations

import functools
from dataclasses import dataclass

from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.pdk import Pdk


class TechError(ValueError):
    """A layout needs a layer or rule that the PDK's descriptor doesn't have."""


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
