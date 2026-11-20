"""Optional schematic queries; physical construction remains the author's choice.

`MatchedNets` is the inspection's; a script's query is the procedural
layouts' host's `matched_nets`."""

from collections.abc import Mapping
from dataclasses import dataclass
from types import MappingProxyType

from ledare.circuit import electrical, symmetry
from ledare.layout.layout import LayoutError
from ledare.schematic.schematic import Block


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

    def __init__(self, block: Block, net: str) -> None:
        module = block.module
        if module.netlist.instances:
            names = ", ".join(sorted(i.name for i in module.netlist.instances))
            raise LayoutError(
                f"{net}: intent assistance does not handle hierarchy ({names})"
            )
        if any(c.HasField("mirrored") for c in module.netlist.intents):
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
        # an intent on an unrelated victim that happens to couple to it.
        scopes = [
            c.mirror_parasitics
            for c in module.netlist.intents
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
        ):
            object.__setattr__(self, name, value)

    @classmethod
    def from_schematic(cls, block: Block, net: str) -> "MatchedNets":
        return cls(block, net)
