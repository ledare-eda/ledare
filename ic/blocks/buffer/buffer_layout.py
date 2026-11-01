"""Layout generator for the buffer."""

from __future__ import annotations

from collections.abc import Mapping

from ic.blocks.buffer.buffer import buffer
from ic.blocks.buffer.buffer_pb2 import BufferParameters
from ic.blocks.inverter.inverter_layout import inverter_layout
from ic.ledare.layout.layout import Layout, LayoutError, layout, single_cuts

_NETS = ("vss", "a", "mid", "y", "vdd")


def _joined(layout: Layout, cuts: Mapping[str, int]) -> None:
    """The stages side by side in `layout`, joined by wires across their
    pins, from the bottom up, each net's vias `cuts` cuts in a row along
    the pins, which stand upright."""
    layout.side_by_side(
        layout.instance("X1", inverter_layout),
        layout.instance("X2", inverter_layout),
    )
    for net in _NETS:
        n = cuts[net]
        layout.connect(net, cuts=n, along="y" if n > 1 else None)


@layout(schematic=buffer)
def buffer_layout(p: BufferParameters, layout: Layout) -> None:
    """The inverters side by side, the second to the right of the first,
    joined by wires across their pins: from the bottom up, ground, the
    input, the node between them, the output and the supply, each through
    vias of two cuts along the pins where its wire has room for them with
    the others', as it finds net by net by joining them so on their own
    (decisions/layout_library.md, "Direct drawing draws one cut unless it
    asks for more, ..."); else of one, which it states."""
    cuts = dict.fromkeys(_NETS, 1)
    for net in _NETS:
        trial = {**cuts, net: 2}
        try:
            _joined(Layout(layout.schematic, layout.pdk), trial)
        except LayoutError:
            continue
        cuts = trial
    single = tuple(net for net in _NETS if cuts[net] == 1)
    if single:
        layout.state(
            single_cuts(
                single,
                why=(
                    "the stages' pins leave no room for two cuts' pads beside "
                    "the other nets' wires across them"
                ),
            )
        )
    _joined(layout, cuts)
