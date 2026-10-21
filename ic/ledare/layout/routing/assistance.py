"""Optional schematic queries; physical construction remains the author's choice."""

from collections.abc import Mapping
from dataclasses import dataclass, field
from types import MappingProxyType
from typing import Literal

from ic.ledare.circuit import electrical, symmetry
from ic.ledare.layout.layout import Layout, LayoutError, Taps, Transistors
from ic.ledare.layout.routing.authoring import Design, Terminal
from ic.ledare.schematic.schematic import Block


@dataclass(frozen=True)
class TerminalPair:
    a: Terminal
    b: Terminal


@dataclass(frozen=True, init=False)
class MatchedNets:
    """An intended pair from validated flat symmetry and direct parasitic scope.

    Both construction forms validate: ``MatchedNets(block, net)`` and
    ``MatchedNets.from_schematic(block, net)``. Matching groups alone do not
    establish a pair. Partial mirrored-device intent and hierarchy are rejected.
    Capacitance/resistance flags describe why the pair is eligible, not a claim
    that its geometry or parasitics match. Excluded capacitances stay excluded
    from electrical verification; this helper does not infer a routing technique.
    """

    a: str
    b: str
    capacitance: bool
    resistance: bool
    images: Mapping[str, str]
    _block: Block = field(repr=False)
    _fingerprint: bytes = field(repr=False)

    def __init__(self, block: Block, net: str) -> None:
        module = block.module
        if module.netlist.instances:
            names = ", ".join(sorted(i.name for i in module.netlist.instances))
            raise LayoutError(
                f"{net}: intent assistance does not handle hierarchy ({names})"
            )
        if any(c.HasField("mirrored") for c in module.netlist.constraints):
            raise LayoutError(f"{net}: partial mirrored-device intent is unsupported")
        try:
            if not symmetry.pairs(module):
                raise LayoutError(f"{net}: no declared full circuit symmetry")
            images = symmetry.mirror(
                {m.name: m for m in block.package.modules}, block.name
            )
        except symmetry.SymmetryError as error:
            raise LayoutError(f"{net}: invalid schematic symmetry: {error}") from error
        mate = images.get(net)
        if mate is None or mate == net:
            raise LayoutError(f"{net}: no distinct schematic counterpart")
        # Require direct selection of this pair (or whole-module intent), not
        # a requirement on an unrelated victim that happens to couple to it.
        scopes = [
            c.mirror_parasitics
            for c in module.netlist.constraints
            if c.HasField("mirror_parasitics")
            and (
                not c.mirror_parasitics.nets
                or {net, mate}.intersection(c.mirror_parasitics.nets)
            )
        ]
        resistance = any(s.resistance for s in scopes)
        capacitance = any(
            electrical.covers(s, "capacitance", (net, other), (mate, images[other]))
            for s in scopes
            for other in images
            if other != net and {net, other} != {mate, images[other]}
        )
        if not (capacitance or resistance):
            raise LayoutError(
                f"{net}, {mate}: no parasitic symmetry intent covers pair"
            )
        for name, value in (
            ("a", net),
            ("b", mate),
            ("capacitance", capacitance),
            ("resistance", resistance),
            ("images", MappingProxyType(images)),
            ("_block", block),
            ("_fingerprint", module.SerializeToString(deterministic=True)),
        ):
            object.__setattr__(self, name, value)

    @classmethod
    def from_schematic(cls, block: Block, net: str) -> "MatchedNets":
        return cls(block, net)

    def terminals(
        self,
        d: Design,
        name: str,
        layout: Layout,
        *,
        row: Transistors | Taps,
        kind: Literal["gate", "sd"],
    ) -> TerminalPair:
        """Select one contact per net in an actual declaration of this layout.

        This must be the query's schematic object, unchanged since selection.
        Missing/multiple contacts require an explicit selection or collector.
        Validate everything before adding one atomic, physically ordered bundle.
        """
        if (
            layout.schematic is not self._block
            or self._fingerprint
            != layout.schematic.module.SerializeToString(deterministic=True)
        ):
            raise LayoutError(f"{name}: foreign or changed schematic for intent query")
        native = layout.native_rows
        if native is None:
            raise LayoutError(f"{name}: layout has no native row placement")
        if not any(r.declaration is row for r in native.rows):
            raise LayoutError(
                f"{name}: row {row.name!r} does not belong to this placement"
            )
        placed = native.row(row)
        selected = []
        for net in (self.a, self.b):
            contacts = [
                c for c in placed.contacts if c.shape.net == net and c.kind == kind
            ]
            if len(contacts) != 1:
                raise LayoutError(
                    f"{name}: {row.name}/{net}/{kind} needs one contact, found {len(contacts)}; "
                    "select contacts or collect them explicitly"
                )
            if contacts[0].shape.layer != "m1":
                raise LayoutError(f"{name}: native row contact must be on m1")
            selected.append(contacts[0])
        sources = [
            c.name for c in sorted(selected, key=lambda c: (c.shape.rect.cx, c.name))
        ]
        bundle = d.bundle(name, sources=sources, layer="m1")
        by_source = {t.source: t for t in bundle.contacts}
        return TerminalPair(by_source[selected[0].name], by_source[selected[1].name])
